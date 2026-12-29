// SPDX-License-Identifier: AGPL-3.0-or-later
//! The header and footer of an imported document, as Quoin's own settings
//! have them: words on one line of each, and one page number.

use quoin_source::{Running, Side};

use crate::notes::{Kind, Notes};

/// Stand for the page number and the count of pages among the words.
pub const PAGE: char = '\u{1}';
pub const PAGES: char = '\u{2}';
/// Stands for the main heading that the page is under.
pub const HEADING: char = '\u{e}';

/// The words for "page" that stand before a number. Quoin writes the number
/// alone.
const PAGE_WORDS: &[&str] = &[
    "page", "pages", "p", "p.", "pp.", "pg", "pg.", "pág.", "página", "pagina", "seite", "side",
    "sida", "strona", "sivu", "tudalen",
];

/// What sets words apart from a number, or from other words.
const BETWEEN: &[char] = &[' ', '\u{a0}', '|', '·', '•', '-', '–', '—', '/', ',', ':'];

/// A header or a footer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Edge {
    pub words: String,
    /// All that is right before the number, such as "Page", where that is all
    /// there is.
    pub beside: Option<String>,
    /// Where the page number is, and whether the count of pages is with it.
    pub number: Option<(Side, bool)>,
    /// Its words were in several places, and are now one after another.
    pub joined: bool,
    /// It has the main heading that the page is under.
    pub heading: bool,
    pub pictures: bool,
    /// What is printed large behind the words of each page.
    pub watermark: Option<String>,
    /// The picture that lies behind them.
    pub behind: Option<Under>,
}

/// A picture behind the words, by what the file calls it, and how large it
/// is in centimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Under {
    pub picture: String,
    pub size: [f64; 2],
}

impl Edge {
    /// One with these words in these places.
    pub fn of(parts: Vec<(Side, String)>) -> Self {
        let mut out = Self::default();
        let mut all = Vec::new();
        let (mut filled, mut before) = (0, None);
        for (side, words) in parts {
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let words = match words.split_once(HEADING) {
                Some((before, after)) => {
                    out.heading = true;
                    let halves = trimmed_apart(before, after).map(|h| h.replace(HEADING, ""));
                    halves.join(" ").trim().to_string()
                }
                None => words,
            };
            filled += usize::from(!words.is_empty());
            before = before.or_else(|| right_before(&words));
            let (words, number) = apart(&words);
            if let Some(count) = number {
                out.number.get_or_insert((side, count));
            }
            if words.chars().any(char::is_alphanumeric) {
                all.push(words);
            }
        }
        out.joined = all.len() > 1;
        out.words = all.join(" · ");
        out.beside = before.filter(|_| filled == 1 && !out.heading);
        out
    }
}

/// The words that the page number ends.
fn right_before(words: &str) -> Option<String> {
    let (before, after) = words.split_once(PAGE)?;
    let count = after.rsplit_once(PAGES);
    let last = count.is_none_or(|(of, _)| of.chars().count() < 12)
        && count.map_or(after, |(_, rest)| rest).is_empty();
    let before = before.strip_suffix([' ', '\u{a0}'])?.trim();
    let said = before.chars().any(char::is_alphanumeric);
    (last && said && !before.contains(PAGES)).then(|| before.to_string())
}

/// The words without the page number, and whether that has the count of
/// pages with it.
fn apart(words: &str) -> (String, Option<bool>) {
    let signs = [PAGE, PAGES];
    let Some((before, after)) = words.split_once(PAGE) else {
        return (words.replace(signs, ""), None);
    };
    // "of" and the like go with the count.
    let (after, count) = match after.split_once(PAGES) {
        Some((of, rest)) if of.chars().count() < 12 => (rest, true),
        _ => (after, false),
    };
    let [before, after] = trimmed_apart(before, after);
    let last = before.rsplit([' ', '(', '[']).next().unwrap_or_default();
    let before = if PAGE_WORDS.contains(&last.to_lowercase().as_str()) {
        &before[..before.len() - last.len()]
    } else {
        before
    };
    let halves = trimmed_apart(before, after);
    let halves: Vec<String> = halves
        .iter()
        .map(|h| h.replace(signs, "").trim().to_string())
        .filter(|h| !h.is_empty())
        .collect();
    (halves.join(" · "), Some(count))
}

/// What is on either side of a number, without what sets it apart: a "|",
/// or a bracket that is on both sides.
fn trimmed_apart<'a>(before: &'a str, after: &'a str) -> [&'a str; 2] {
    let mut halves = [before, after];
    loop {
        halves = [
            halves[0].trim_end_matches(BETWEEN),
            halves[1].trim_start_matches(BETWEEN),
        ];
        let inside = [('(', ')'), ('[', ']')].iter().find_map(|(open, close)| {
            let before = halves[0].strip_suffix(*open)?;
            Some([before, halves[1].strip_prefix(*close)?])
        });
        match inside {
            Some(less) => halves = less,
            None => return halves,
        }
    }
}

/// The settings with this header and footer, which every page gets, with
/// notes on what these have no room for. `sign` shows how a page is
/// numbered, and `others` are those of only some pages.
pub fn settle(
    header: Edge,
    footer: Edge,
    others: &[Edge],
    sign: &str,
    notes: &mut Notes,
) -> Running {
    for edge in [&header, &footer].into_iter().filter(|e| e.joined) {
        notes.add(Kind::OneLine, format!("“{}”", edge.words));
    }
    for edge in others {
        let known = [&header, &footer].iter().any(|e| e.words == edge.words);
        if !known && !edge.words.is_empty() {
            notes.add(Kind::HeadersFooters, format!("“{}”", edge.words));
        }
    }
    // All pages get the same, as with the words, so what is across only some
    // of them stays out.
    let across = header.watermark.as_ref().or(footer.watermark.as_ref());
    let mark = across.cloned().unwrap_or_default();
    for edge in [&header, &footer].into_iter().chain(others) {
        if edge.pictures {
            notes.add(Kind::HeadersFooters, "a picture");
        }
        if let Some(words) = edge.watermark.as_ref().filter(|w| **w != mark) {
            notes.add(Kind::Watermark, format!("“{words}”"));
        }
    }
    // Quoin prints one number. The foot of the page is where most are.
    let number = footer.number.map(|n| (false, n));
    let number = number.or_else(|| header.number.map(|n| (true, n)));
    let beside = match number {
        Some((true, _)) => header.beside.clone(),
        Some((false, _)) => footer.beside.clone(),
        None => None,
    };
    let chapter = header.heading || others.iter().any(|e| e.heading);
    let mut out = Running {
        chapter,
        header: header.words,
        footer: footer.words,
        mark,
        ..Default::default()
    };
    if let Some((top, (side, count))) = number {
        let of = if count { " of 1" } else { "" };
        out.numbers = Some(format!("\"{sign}{of}\""));
        (out.top, out.side) = (top, side);
        if let Some(words) = beside.filter(|_| !(top && chapter)) {
            out.beside = true;
            *(if top {
                &mut out.header
            } else {
                &mut out.footer
            }) = words;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_across_some_pages_are_not_put_on_all() {
        let with = |words: &str| Edge {
            watermark: Some(words.into()),
            ..Edge::default()
        };
        let settled = |header, others: &[Edge]| {
            let mut notes = Notes::default();
            let made = settle(header, Edge::default(), others, "1", &mut notes);
            (made.mark, notes.sentences())
        };
        let said = |words: &str| vec![format!("The watermark “{words}” was left out.")];
        // On the cover alone.
        let cover = settled(Edge::default(), &[with("SAMPLE")]);
        assert_eq!(cover, (String::new(), said("SAMPLE")));
        // Another on the cover, and the same.
        let both = settled(with("DRAFT"), &[with("SAMPLE")]);
        assert_eq!(both, ("DRAFT".into(), said("SAMPLE")));
        let same = settled(with("DRAFT"), &[with("DRAFT")]);
        assert_eq!(same, ("DRAFT".into(), vec![]));
    }

    #[test]
    fn a_number_leaves_the_words_whole() {
        let page = |words: &str| {
            words
                .replace('#', &PAGE.to_string())
                .replace('N', &PAGES.to_string())
        };
        for (words, left, count) in [
            ("Report (draft) – Page #", "Report (draft)", false),
            ("# (draft)", "(draft)", false),
            ("Report (page # of N)", "Report", true),
            ("Report | Page (#)", "Report", false),
            ("- # -", "", false),
            ("[#] Harbours", "Harbours", false),
            ("Harbours # Trust", "Harbours · Trust", false),
        ] {
            assert_eq!(apart(&page(words)), (left.into(), Some(count)), "{words}");
        }
    }
}
