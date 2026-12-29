// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines, colours and widths of a table (issue #416), in Word's words.
//! Lines go on the table as a whole where they can, so that a row added in
//! Word has them too. A cell only says where its own are not those.

use std::fmt::Write as _;

use typst_html::HtmlElement;

use crate::dom::{Placed, words_of};
use crate::table_look::{self, Edges, Line, Width};

/// How a table as a whole looks.
pub(crate) struct Table {
    /// Its lines, when it has any but the usual ones.
    lines: Option<Whole>,
    widths: Option<Vec<Width>>,
    /// In twentieths of a point, where the document says anything of them.
    columns: Vec<usize>,
    heights: Vec<Option<f64>>,
}

/// The lines of the whole table, and how many rows and columns it has.
struct Whole {
    round: Edges,
    /// Between two rows, and between two columns.
    level: Option<Line>,
    upright: Option<Line>,
    rows: usize,
    columns: usize,
}

/// What a cell says of itself: its words' place, its colour and its lines.
#[derive(Default, Clone)]
pub(crate) struct Cell<'a> {
    edges: Option<Edges>,
    fill: Option<&'a str>,
    stands: Option<&'a str>,
    turned: Option<&'a str>,
}

impl Table {
    pub(crate) fn of(table: &HtmlElement, rows: &[Vec<Placed>], columns: usize) -> Self {
        let mut heights = table_look::heights(table);
        for (n, row) in rows.iter().enumerate() {
            for c in row.iter().filter(|c| table_look::turned(c.cell).is_some()) {
                let letters = words_of(c.cell).chars().count();
                table_look::grow(&mut heights, n, c.down, letters);
            }
        }
        Self {
            lines: Whole::of(rows, columns),
            widths: table_look::widths(table).filter(|w| w.len() == columns),
            columns: Vec::new(),
            heights,
        }
    }

    /// Whether some columns share what those that fit their words leave.
    pub(crate) fn fits(&self) -> bool {
        self.widths.is_some()
    }

    /// The width of the whole table, for its properties. One in an item of a
    /// list has only the `room` there.
    pub(crate) fn width(&self, room: Option<usize>) -> String {
        match room {
            Some(room) if self.is_wide() => {
                format!("<w:tblW w:w=\"{room}\" w:type=\"dxa\"/>")
            }
            None if self.is_wide() => "<w:tblW w:w=\"5000\" w:type=\"pct\"/>".into(),
            _ => "<w:tblW w:w=\"0\" w:type=\"auto\"/>".into(),
        }
    }

    /// Whether it goes from one side to the other.
    pub(crate) fn is_wide(&self) -> bool {
        let shared = |w: &Width| matches!(w, Width::Part(_));
        self.widths.iter().flatten().any(shared)
    }

    /// Its lines, for its properties. Empty where the style's are right.
    pub(crate) fn lines(&self) -> String {
        let Some(whole) = &self.lines else {
            return String::new();
        };
        let [top, right, bottom, left] = &whole.round;
        let mut out = String::from("<w:tblBorders>");
        for (side, line) in [
            ("top", top),
            ("left", left),
            ("bottom", bottom),
            ("right", right),
            ("insideH", &whole.level),
            ("insideV", &whole.upright),
        ] {
            border(&mut out, side, line.as_ref());
        }
        out.push_str("</w:tblBorders>");
        out
    }

    pub(crate) fn has_lines(&self) -> bool {
        self.lines.is_some()
    }

    /// The widths of the columns in twentieths of a point, in a table `room`
    /// wide, and whether every one is known. One that fits its words has
    /// what those want, by `fits`, and the others share what is left.
    pub(crate) fn columns(
        &mut self,
        table: &HtmlElement,
        room: usize,
        fits: &[usize],
    ) -> (Vec<usize>, bool) {
        let Some(widths) = &self.widths else {
            return (fits.to_vec(), false);
        };
        let all = room as f64;
        let shares = table_look::shares(table, all / 20.0);
        let known = shares.is_some();
        let columns = shares.unwrap_or_else(|| {
            let fits: Vec<f64> = fits.iter().map(|w| *w as f64 / 20.0).collect();
            let laid = table_look::laid(widths, all / 20.0, &fits);
            laid.iter().map(|w| w * 20.0 / all).collect()
        });
        let columns: Vec<usize> = columns.iter().map(|s| (s * all) as usize).collect();
        self.columns.clone_from(&columns);
        (columns, known)
    }

    /// How high the row `n` is at the least.
    pub(crate) fn height(&self, n: usize) -> Option<String> {
        let points = self.heights.get(n).copied().flatten()?;
        let high = (points * 20.0).round();
        Some(format!(
            "<w:trHeight w:val=\"{high}\" w:hRule=\"atLeast\"/>"
        ))
    }

    /// The width that a cell over `across` columns from `at` asks for.
    pub(crate) fn wide(&self, at: usize, across: usize) -> String {
        let columns = self.columns.get(at..at + across);
        let wide = columns.map(|c| c.iter().sum::<usize>());
        wide.map_or(String::new(), |w| {
            format!("<w:tcW w:w=\"{w}\" w:type=\"dxa\"/>")
        })
    }

    /// What `cell` says that the table as a whole does not, where it covers
    /// `rows` and `columns`.
    pub(crate) fn cell(
        &self,
        cell: &Cell,
        rows: std::ops::Range<usize>,
        columns: std::ops::Range<usize>,
    ) -> String {
        let mut out = String::new();
        if let (Some(whole), Some(own)) = (&self.lines, &cell.edges) {
            let [top, right, bottom, left] = &whole.round;
            let at = |edge: bool, round, between| if edge { round } else { between };
            let wanted = [
                ("top", at(rows.start == 0, top, &whole.level), &own[0]),
                (
                    "left",
                    at(columns.start == 0, left, &whole.upright),
                    &own[3],
                ),
                (
                    "bottom",
                    at(rows.end >= whole.rows, bottom, &whole.level),
                    &own[2],
                ),
                (
                    "right",
                    at(columns.end >= whole.columns, right, &whole.upright),
                    &own[1],
                ),
            ];
            let mut borders = String::new();
            for (side, table, own) in wanted {
                if table != own {
                    border(&mut borders, side, own.as_ref());
                }
            }
            if !borders.is_empty() {
                let _ = write!(out, "<w:tcBorders>{borders}</w:tcBorders>");
            }
        }
        if let Some(fill) = cell.fill {
            let _ = write!(
                out,
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>"
            );
        }
        match cell.turned {
            Some("up") => out.push_str("<w:textDirection w:val=\"btLr\"/>"),
            Some(_) => out.push_str("<w:textDirection w:val=\"tbRl\"/>"),
            None => {}
        }
        match cell.stands {
            Some("middle") => out.push_str("<w:vAlign w:val=\"center\"/>"),
            Some(_) => out.push_str("<w:vAlign w:val=\"bottom\"/>"),
            None => {}
        }
        out
    }
}

impl<'a> Cell<'a> {
    pub(crate) fn of(cell: &'a HtmlElement) -> Self {
        Self {
            edges: table_look::lines(cell),
            fill: table_look::fill(cell),
            stands: table_look::standing(cell),
            turned: table_look::turned(cell),
        }
    }
}

impl Whole {
    /// Reads the lines off the corners. Between the rows they are those over
    /// the last row, which a new one goes under.
    fn of(rows: &[Vec<Placed>], columns: usize) -> Option<Self> {
        let first = rows.first()?.first()?;
        let last = rows.iter().rev().find_map(|row| row.first())?;
        let start = table_look::lines(first.cell)?;
        let end = table_look::lines(last.cell)?;
        let cells = || rows.iter().flatten();
        let ends = |c: &&Placed| c.at + c.across >= columns;
        let right = cells().rfind(ends).and_then(|c| table_look::lines(c.cell));
        let inside = cells().rfind(|c| c.at > 0);
        let inside = inside.and_then(|c| table_look::lines(c.cell));
        let [top, _, _, left] = start;
        let [over, _, bottom, _] = end;
        Some(Self {
            round: [top, right.and_then(|[_, r, _, _]| r), bottom, left],
            level: over.filter(|_| rows.len() > 1),
            upright: inside.and_then(|[_, _, _, l]| l),
            rows: rows.len(),
            columns,
        })
    }
}

fn border(out: &mut String, side: &str, line: Option<&Line>) {
    let Some(line) = line else {
        let _ = write!(out, "<w:{side} w:val=\"nil\"/>");
        return;
    };
    let kind = match line.kind {
        "solid" => "single",
        kind => kind,
    };
    // In eighths of a point, and Word has none thinner than two of them.
    let size = (line.points * 8.0).round().clamp(2.0, 96.0);
    let _ = write!(
        out,
        "<w:{side} w:val=\"{kind}\" w:sz=\"{size}\" w:space=\"0\" w:color=\"{}\"/>",
        line.colour
    );
}
