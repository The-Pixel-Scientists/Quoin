// SPDX-License-Identifier: AGPL-3.0-or-later
//! The header and footer of an imported document, as Quoin's own settings
//! have them: words on one line of each, and one page number.

use quoin_source::{Running, Side};

use crate::notes::{Kind, Notes};

/// Stand for the page number and the count of pages among the words.
pub const PAGE: char = '\u{1}';
pub const PAGES: char = '\u{2}';

/// The words for "page" that stand before a number. Quoin writes the number
/// alone.
const PAGE_WORDS: &[&str] = &[
    "page", "pages", "p", "p.", "pp.", "pg", "pg.", "pág.", "página", "pagina", "seite", "side",
    "sida", "strona", "sivu", "tudalen",
];

/// What sets words apart from a number, or from other words.
const BETWEEN: &[char] = &[
    ' ', '\u{a0}', '|', '·', '•', '-', '–', '—', '/', ',', ':', '(', ')', '[', ']',
];

/// A header or a footer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Edge {
    pub words: String,
    /// Where the page number is, and whether the count of pages is with it.
    pub number: Option<(Side, bool)>,
    /// Its words were in several places, and are now one after another.
    pub joined: bool,
    pub pictures: bool,
    /// What is printed large behind the words of each page.
    pub watermark: Option<String>,
}

impl Edge {
    /// One with these words in these places.
    pub fn of(parts: Vec<(Side, String)>) -> Self {
        let mut out = Self::default();
        let mut all = Vec::new();
        for (side, words) in parts {
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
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
        out
    }
}

/// The words without the page number, and whether that has the count of
/// pages with it.
fn apart(words: &str) -> (String, Option<bool>) {
    let signs = [PAGE, PAGES];
    let Some((before, after)) = words.split_once(PAGE) else {
        return (words.replace(signs, ""), None);
    };
    let trimmed = before.trim_end_matches(BETWEEN);
    let last = trimmed.rsplit(' ').next().unwrap_or_default();
    let before = if PAGE_WORDS.contains(&last.to_lowercase().as_str()) {
        &trimmed[..trimmed.len() - last.len()]
    } else {
        trimmed
    };
    // "of" and the like go with the count.
    let (after, count) = match after.split_once(PAGES) {
        Some((of, rest)) if of.chars().count() < 12 => (rest, true),
        _ => (after, false),
    };
    let halves = [
        before.trim_end_matches(BETWEEN),
        after.trim_start_matches(BETWEEN),
    ];
    let halves: Vec<String> = halves
        .iter()
        .map(|h| h.replace(signs, "").trim().to_string())
        .filter(|h| !h.is_empty())
        .collect();
    (halves.join(" · "), Some(count))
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
    for edge in [&header, &footer].into_iter().chain(others) {
        if edge.pictures {
            notes.add(Kind::HeadersFooters, "a picture");
        }
        if let Some(words) = &edge.watermark {
            notes.add(Kind::Watermark, format!("“{words}”"));
        }
    }
    // Quoin prints one number. The foot of the page is where most are.
    let number = footer.number.map(|n| (false, n));
    let number = number.or_else(|| header.number.map(|n| (true, n)));
    let mut out = Running {
        header: header.words,
        footer: footer.words,
        ..Default::default()
    };
    if let Some((top, (side, count))) = number {
        let of = if count { " of 1" } else { "" };
        out.numbers = Some(format!("\"{sign}{of}\""));
        (out.top, out.side) = (top, side);
    }
    out
}
