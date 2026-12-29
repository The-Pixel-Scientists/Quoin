// SPDX-License-Identifier: AGPL-3.0-or-later
//! The charts of an OpenDocument file, as Word has them, with the numbers
//! that each has in a small table of its own.

use std::collections::HashMap;

use roxmltree::Node;

use super::write::escaped;
use crate::xml::{attr, child, elements, words};

/// Rows and columns further on than this are left out.
const MOST: usize = 32_000;

/// What is in each cell, by its column and row.
type Cells = HashMap<(usize, usize), String>;

/// The chart in `document`, as what is in Word's `chartSpace`.
pub(super) fn written(document: Node) -> Option<String> {
    let is = |n: &Node| n.tag_name().name() == "chart" && child(*n, "plot-area").is_some();
    let chart = document.descendants().find(is)?;
    let area = child(chart, "plot-area")?;
    let cells = cells(child(chart, "table")?);
    let kind = attr(chart, "class").unwrap_or_default();
    let kind = kind.rsplit(':').next().unwrap_or_default();
    // Bars that lie down are said to be ones that stand, turned.
    let style = attr(area, "style-name");
    let turned = document.descendants().any(|n| {
        n.tag_name().name() == "style"
            && attr(n, "name") == style
            && child(n, "chart-properties").and_then(|p| attr(p, "vertical")) == Some("true")
    });
    let element = match kind {
        "line" | "area" | "stock" | "filled-radar" | "radar" => "lineChart",
        "circle" | "ring" => "pieChart",
        "scatter" | "bubble" => "scatterChart",
        _ => "barChart",
    };
    let axes = || elements(area).filter(|n| n.tag_name().name() == "axis");
    let names = axes().find_map(|a| child(a, "categories"));
    let names = names.and_then(|c| attr(c, "cell-range-address"));
    let all: String = elements(area)
        .filter(|n| n.tag_name().name() == "series")
        .map(|s| {
            let of = |name: &str| attr(s, name).map(|at| said(at, &cells)).unwrap_or_default();
            let name = of("label-cell-address");
            let values = cached("num", &of("values-cell-range-address"));
            let across = child(s, "domain").and_then(|d| attr(d, "cell-range-address"));
            let shown = match (element, across.or(names)) {
                ("scatterChart", at) => {
                    let along = at.map(|at| said(at, &cells)).unwrap_or_default();
                    format!(
                        "<w:xVal>{}</w:xVal><w:yVal>{values}</w:yVal>",
                        cached("num", &along)
                    )
                }
                (_, at) => {
                    let along = at.map(|at| said(at, &cells)).unwrap_or_default();
                    format!(
                        "<w:cat>{}</w:cat><w:val>{values}</w:val>",
                        cached("str", &along)
                    )
                }
            };
            format!(
                "<w:ser><w:tx>{}</w:tx>{shown}</w:ser>",
                cached("str", &name)
            )
        })
        .collect();
    let title = |n: Option<Node>| {
        let said = n.map(words).unwrap_or_default();
        match said.trim() {
            "" => String::new(),
            said => {
                let said = escaped(said);
                format!("<w:title><w:tx><a:p>{said}</a:p></w:tx></w:title>")
            }
        }
    };
    let axis = |dimension: &str, element: &str| {
        let is = |a: &Node| attr(*a, "dimension") == Some(dimension);
        let title = title(axes().find(is).and_then(|a| child(a, "title")));
        format!("<w:{element}>{title}</w:{element}>")
    };
    let lies = if turned { "bar" } else { "col" };
    Some(format!(
        "<w:chart>{}<w:plotArea><w:{element}><w:barDir w:val=\"{lies}\"/>{all}</w:{element}>{}{}</w:plotArea></w:chart>",
        title(child(chart, "title")),
        axis("x", "catAx"),
        axis("y", "valAx")
    ))
}

/// What is in the table of a chart.
fn cells(table: Node) -> Cells {
    let mut out = Cells::new();
    let rows = table
        .descendants()
        .filter(|n| n.tag_name().name() == "table-row");
    for (row, n) in rows.enumerate().take(MOST) {
        for (column, cell) in elements(n).enumerate().take(MOST) {
            let said = match attr(cell, "value") {
                Some(number) => number.to_owned(),
                None => words(cell),
            };
            if !said.trim().is_empty() && !said.contains("NaN") {
                out.insert((column, row), said);
            }
        }
    }
    out
}

/// What is in the cells from one place to another, such as
/// `local-table.$B$2:.$B$5`, each with where it comes.
fn said(range: &str, cells: &Cells) -> Vec<(usize, String)> {
    let first = range.split_whitespace().next().unwrap_or_default();
    let (from, to) = first.split_once(':').unwrap_or((first, first));
    let Some((from, to)) = place(from).zip(place(to)) else {
        return Vec::new();
    };
    let down = from.1..=to.1.min(from.1 + MOST);
    let all = down.flat_map(|row| (from.0..=to.0.min(from.0 + MOST)).map(move |c| (c, row)));
    let all = all.take(MOST).enumerate();
    all.filter_map(|(n, at)| Some((n, cells.get(&at)?.clone())))
        .collect()
}

/// The column and row of a cell such as `local-table.$B$2`, from 0.
fn place(cell: &str) -> Option<(usize, usize)> {
    let cell = cell.rsplit('.').next()?.replace('$', "");
    let digits = cell.find(|c: char| c.is_ascii_digit())?;
    let (letters, row) = cell.split_at(digits);
    let mut column = 0usize;
    for c in letters.bytes() {
        let letter = usize::from(c.to_ascii_uppercase().checked_sub(b'A')?);
        column = column.checked_mul(26)?.checked_add(letter + 1)?;
    }
    Some((
        column.checked_sub(1)?,
        row.parse::<usize>().ok()?.checked_sub(1)?,
    ))
}

/// `all` as what Word keeps of the cells that a chart is of.
fn cached(kind: &str, all: &[(usize, String)]) -> String {
    let points = all.iter().map(|(n, said)| {
        let said = escaped(said.trim());
        format!("<w:pt w:idx=\"{n}\"><w:v>{said}</w:v></w:pt>")
    });
    format!(
        "<w:{kind}Cache>{}</w:{kind}Cache>",
        points.collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_found_by_where_they_are() {
        assert_eq!(place("local-table.$B$2"), Some((1, 1)));
        assert_eq!(place(".AA10"), Some((26, 9)));
        assert_eq!(place("local-table"), None);
        let cells = Cells::from([((1, 1), "9".into()), ((1, 3), "4".into())]);
        let found = said("local-table.$B$2:.$B$4", &cells);
        assert_eq!(found, [(0, "9".into()), (2, "4".into())]);
    }
}
