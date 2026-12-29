// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words set out in columns with tabs, at stops that somebody put there (issue
//! #546): the answers to choose from under a question, or a programme. Tabs in
//! Quoin are all the same distance apart, so these are a table without lines.

use roxmltree::Node;

use super::blocks::Piece;
use super::{Word, tabs};
use crate::model::{Block, Cell, Inline, Mark, Table, plain, shares, without_mark};

/// About how wide a letter is, in centimetres.
const LETTER: f64 = 0.17;
/// The same where it is not to be too low, and how far apart tabs stop.
const WIDER: f64 = 0.19;
const PLACES: f64 = 1.27;
const TWIPS: f64 = 1440.0 / 2.54;

#[derive(Debug)]
pub(super) struct Columns {
    /// How far across each stop is, in centimetres.
    stops: Vec<f64>,
    cells: Vec<Vec<Inline>>,
}

impl Word<'_> {
    /// Where the tabs of a paragraph stop, when all of them only put words
    /// under each other.
    pub(super) fn column_stops(&self, node: Node) -> Vec<f64> {
        let stops = self.stops_of(node);
        match stops.iter().all(tabs::Stop::is_plain) {
            #[allow(clippy::cast_precision_loss)]
            true => stops.iter().map(|s| s.across() as f64 / TWIPS).collect(),
            false => Vec::new(),
        }
    }

    /// `pieces`, with a table for the words with tabs between them that have
    /// three columns or more. For two, such as a word and what it is about, a
    /// tab does well enough where it gets to the same place on each line.
    pub(super) fn settle_columns(&self, pieces: Vec<Piece>) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut pieces = pieces.into_iter().peekable();
        while let Some(piece) = pieces.next() {
            let Piece::Columns(row, as_it_is) = piece else {
                out.push(piece);
                continue;
            };
            let set_in = matches!(*as_it_is, Piece::More(_));
            let (mut rows, mut paragraphs) = (vec![row], vec![*as_it_is]);
            while let Some(Piece::Columns(row, as_it_is)) = pieces.next_if(|p| {
                matches!(p, Piece::Columns(row, as_it_is)
                    if row.stops == rows[0].stops
                        && matches!(**as_it_is, Piece::More(_)) == set_in)
            }) {
                rows.push(row);
                paragraphs.push(*as_it_is);
            }
            let level = rows.iter().all(|r| r.reaches() == rows[0].reaches());
            if level && rows.iter().all(|r| r.cells.len() < 3) {
                out.append(&mut paragraphs);
            } else if set_in {
                out.push(Piece::More(self.in_columns(rows)));
            } else {
                out.push(Piece::Table {
                    table: self.in_columns(rows),
                    bookmarks: Vec::new(),
                    set_in: false,
                });
            }
        }
        out
    }

    /// The table that `rows` are.
    fn in_columns(&self, rows: Vec<Columns>) -> Block {
        let stops = rows.first().map_or_else(Vec::new, |r| r.stops.clone());
        let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(1);
        #[allow(clippy::cast_precision_loss)]
        let width = self.text_width as f64 / TWIPS / self.page_columns.max(1) as f64;
        let mut widths = Vec::new();
        let mut from = 0.0;
        for stop in stops.iter().copied().take(columns - 1) {
            widths.push(stop - from);
            from = stop;
        }
        // At least as wide as the one before it, where the page has no more.
        let least = widths.last().copied().unwrap_or(1.0).min(2.0);
        widths.push((width - from).max(least));
        let bold = |r: &Columns| r.cells.iter().all(|c| all_bold(c));
        let headed = rows.len() > 1 && bold(&rows[0]) && !rows[1..].iter().any(bold);
        let rows = rows.into_iter().enumerate().map(|(n, row)| {
            let mut cells: Vec<Cell> = (row.cells.into_iter())
                .map(|words| match n == 0 && headed {
                    true => without_mark(words, Mark::Strong),
                    false => words,
                })
                .map(|words| Cell::new(vec![Block::Paragraph(words)]))
                .collect();
            cells.resize_with(columns, || Cell::new(Vec::new()));
            cells
        });
        let mut rows: Vec<_> = rows.collect();
        let header = rows.drain(..usize::from(headed)).collect();
        Block::Table(Table {
            widths: shares(&widths),
            lines: quoin_source::Lines::None,
            header,
            rows,
            ..Table::default()
        })
    }
}

impl Columns {
    /// Which of the places that tabs have in Quoin the first one gets to.
    fn reaches(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let long = plain(&self.cells[0]).trim().chars().count() as f64;
        ((long * WIDER + 0.1) / PLACES).ceil()
    }

    /// The words of a paragraph with a tab between any two columns, or nothing
    /// where one of them does not get to the stop that is meant for it.
    pub(super) fn of(runs: &[Inline], stops: &[f64]) -> Option<Self> {
        let cells = split(runs);
        let first = plain(cells.first()?);
        let first = first.trim();
        // A number or a bullet that somebody typed.
        let typed = first.chars().count() < 4 && !first.chars().all(char::is_alphanumeric);
        if cells.len() < 2 || cells.len() > stops.len() + 1 || typed && cells.len() < 4 {
            return None;
        }
        let mut from = 0.0;
        for (words, stop) in cells.iter().zip(stops) {
            #[allow(clippy::cast_precision_loss)]
            let long = plain(words).trim().chars().count() as f64 * LETTER;
            if from + long > *stop {
                return None;
            }
            from = *stop;
        }
        Some(Self {
            stops: stops.to_vec(),
            cells: cells.into_iter().map(trimmed).collect(),
        })
    }
}

fn all_bold(words: &[Inline]) -> bool {
    let mut words = words
        .iter()
        .filter(|w| !plain(std::slice::from_ref(w)).trim().is_empty());
    words.all(|w| matches!(w, Inline::Marked(Mark::Strong, _)))
}

/// `runs` cut at each tab, also at those in bold words and the like.
fn split(runs: &[Inline]) -> Vec<Vec<Inline>> {
    let mut out = vec![Vec::new()];
    for run in runs {
        let (parts, around): (_, &dyn Fn(Vec<Inline>) -> Inline) = match run {
            Inline::Tab => {
                out.push(Vec::new());
                continue;
            }
            Inline::Marked(mark, body) => (split(body), &|b| Inline::Marked(*mark, b)),
            Inline::Coloured(colour, body) => {
                (split(body), &|b| Inline::Coloured(colour.clone(), b))
            }
            other => {
                out.last_mut()
                    .into_iter()
                    .for_each(|l| l.push(other.clone()));
                continue;
            }
        };
        for (n, part) in parts.into_iter().enumerate() {
            if n > 0 {
                out.push(Vec::new());
            }
            if !part.is_empty() {
                out.last_mut()
                    .into_iter()
                    .for_each(|l| l.push(around(part.clone())));
            }
        }
    }
    out
}

fn trimmed(mut words: Vec<Inline>) -> Vec<Inline> {
    if let Some(Inline::Text(first)) = words.first_mut() {
        *first = first.trim_start().to_string();
    }
    if let Some(Inline::Text(last)) = words.last_mut() {
        *last = last.trim_end().to_string();
    }
    words
}
