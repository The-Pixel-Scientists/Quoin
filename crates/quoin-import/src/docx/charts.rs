// SPDX-License-Identifier: AGPL-3.0-or-later
//! Charts and SmartArt (issue #554). A chart in a Word file has its numbers
//! with it, so it becomes one of Quoin's own, over a CSV file. SmartArt is
//! drawn from a list of words, and comes in as that list.

use std::collections::HashMap;

use quoin_source::{ChartKind, DataItem, NumberStyle};
use roxmltree::{Document, Node};

use crate::model::{Block, Form, Inline};
use crate::xml::{attr, child, elements, words};

/// The most columns that one of Quoin's charts draws, as it has no more
/// colours that can be told apart.
const MOST_DRAWN: usize = 8;

/// A place further along than this is a mistake, or meant to fill the memory:
/// Word draws no more points in a series.
const MOST_POINTS: usize = 32_000;

/// More points of SmartArt than this are left out, as those of a file made to
/// go round in circles would never end.
const MOST_ITEMS: usize = 2_000;

/// Deeper than this the points of SmartArt are left out.
const MOST_LEVELS: usize = 8;

/// A chart, before its numbers have a file.
pub(super) struct Chart {
    pub(super) title: Option<String>,
    pub(super) csv: String,
    /// What it shows, for people who cannot see it.
    pub(super) alt: String,
    kind: ChartKind,
    names: Vec<String>,
    titles: [Option<String>; 2],
    percent: bool,
}

/// One line, or one colour of bars.
struct Series {
    name: String,
    /// The name or the number along the axis for each point, by its place.
    along: Vec<(usize, String)>,
    values: Vec<(usize, String)>,
    percent: bool,
}

impl Chart {
    pub(super) fn read(part: &str) -> Option<Self> {
        let tree = Document::parse(part).ok()?;
        let chart = child(tree.root_element(), "chart")?;
        let area = child(chart, "plotArea")?;
        let groups: Vec<Node> = elements(area)
            .filter(|n| n.tag_name().name().ends_with("Chart"))
            .collect();
        let first = groups.first()?;
        let points =
            first.tag_name().name() == "scatterChart" || first.tag_name().name() == "bubbleChart";
        let kind = match first.tag_name().name() {
            _ if points => ChartKind::Points,
            "lineChart" | "line3DChart" | "areaChart" | "area3DChart" | "stockChart" => {
                ChartKind::Line
            }
            "pieChart" | "pie3DChart" | "doughnutChart" | "ofPieChart" => ChartKind::Bar,
            _ if child(*first, "barDir").and_then(|d| attr(d, "val")) == Some("bar") => {
                ChartKind::Bar
            }
            _ => ChartKind::Column,
        };
        let all = groups.iter().flat_map(|g| elements(*g));
        let all = all.filter(|n| n.tag_name().name() == "ser");
        let mut series: Vec<Series> = all.enumerate().map(|(n, s)| Series::read(s, n)).collect();
        series.retain(|s| !s.values.is_empty());
        if series.is_empty() {
            return None;
        }
        let titles = titles(area);
        let title = child(chart, "title").and_then(title_of);
        let mut names = vec![titles[0].clone().unwrap_or_else(|| "Name".into())];
        for s in &series {
            let mut name = s.name.clone();
            let mut n = 2;
            while names.contains(&name) {
                name = format!("{} {n}", s.name);
                n += 1;
            }
            names.push(name);
        }
        let mut rows = vec![names.clone()];
        rows.extend(if points {
            scattered(&series)
        } else {
            beside(&series)
        });
        let of = match kind {
            ChartKind::Column => "Column chart",
            ChartKind::Bar => "Bar chart",
            ChartKind::Line => "Line chart",
            ChartKind::Points => "Chart of points",
        };
        let alt = match &title {
            Some(title) => format!("{of}: {title}"),
            None => format!("{of} of {}", listed(&names[1..])),
        };
        Some(Self {
            alt,
            title,
            csv: rows.iter().map(|r| line(r)).collect(),
            kind,
            names,
            percent: series.iter().all(|s| s.percent),
            titles,
        })
    }

    /// The call that draws it from its numbers in `file`.
    pub(super) fn call(self, file: String) -> String {
        let style = NumberStyle {
            percent: self.percent,
            ..NumberStyle::default()
        };
        let mut names = self.names;
        let item = if names.len() > MOST_DRAWN + 1 {
            DataItem::Table {
                file,
                at: Vec::new(),
                columns: None,
                headings: None,
                rows: None,
                style,
            }
        } else {
            let y = names.split_off(1);
            let [x_title, y_title] = self.titles;
            DataItem::Chart {
                file,
                at: Vec::new(),
                kind: self.kind,
                x: names.remove(0),
                y,
                names: None,
                x_title,
                y_title,
                style,
            }
        };
        item.to_call()
    }
}

impl Series {
    fn read(node: Node, n: usize) -> Self {
        let name = child(node, "tx").map(|tx| said(tx).into_iter().map(|(_, w)| w));
        let name = name.into_iter().flatten().collect::<Vec<_>>().join(" ");
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let part = |names: [&str; 2]| names.iter().find_map(|name| child(node, name));
        let values = part(["val", "yVal"]);
        let form = values.and_then(|v| v.descendants().find(|n| n.has_tag_name_of("formatCode")));
        Self {
            name: match name.is_empty() {
                true => format!("Series {}", n + 1),
                false => name,
            },
            along: part(["cat", "xVal"]).map(said).unwrap_or_default(),
            values: values.map(said).unwrap_or_default(),
            percent: form.is_some_and(|f| words(f).contains('%')),
        }
    }
}

trait Named {
    fn has_tag_name_of(&self, name: &str) -> bool;
}

impl Named for Node<'_, '_> {
    fn has_tag_name_of(&self, name: &str) -> bool {
        self.tag_name().name() == name
    }
}

/// What the file keeps of the cells that `node` is of: each with its place.
/// Of names in several levels, the lowest.
fn said(node: Node) -> Vec<(usize, String)> {
    let cache = node.descendants().find(|n| {
        matches!(
            n.tag_name().name(),
            "strCache" | "numCache" | "strLit" | "numLit" | "lvl"
        )
    });
    let Some(cache) = cache else {
        return Vec::new();
    };
    let form = child(cache, "formatCode").map(words).unwrap_or_default();
    let number = cache.tag_name().name().starts_with("num");
    let points = elements(cache).filter(|n| n.has_tag_name_of("pt"));
    let read = |p: Node| {
        let word = words(child(p, "v")?);
        let word = match word.trim().parse::<f64>() {
            Ok(n) if number => written(n, &form),
            _ => word.split_whitespace().collect::<Vec<_>>().join(" "),
        };
        let at = attr(p, "idx")?.parse().ok()?;
        (at < MOST_POINTS).then_some((at, word))
    };
    points.filter_map(read).collect()
}

/// `n` without what a computer adds to a number, such as in
/// 4.4000000000000004. One that `form` shows as a date is a date.
fn written(n: f64, form: &str) -> String {
    let form = form.to_lowercase();
    let plain = form.split(['"', '[', ']']).step_by(2).collect::<String>();
    if plain.contains("yy") && (1.0..2_958_466.0).contains(&n) {
        let (year, month, day) = date(n as i64);
        return match plain.contains('d') || plain.contains('m') {
            true => format!("{year}-{month:02}-{day:02}"),
            false => year.to_string(),
        };
    }
    let short = format!("{n:.12}");
    let short = short.trim_end_matches('0').trim_end_matches('.');
    match short {
        "0" | "-0" if n != 0.0 => n.to_string(),
        short => short.to_string(),
    }
}

/// The date that Excel's number for a day is of.
fn date(days: i64) -> (i64, i64, i64) {
    // It counts a 29 February 1900 that there never was.
    let days = days + i64::from(days < 60) - 25_569 + 719_468;
    let era = days.div_euclid(146_097);
    let in_era = days.rem_euclid(146_097);
    let year = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * year + year / 4 - year / 100);
    let month = (5 * in_year + 2) / 153;
    let day = in_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day)
}

/// The words of a title, where it has some of its own.
fn title_of(node: Node) -> Option<String> {
    let text = child(node, "tx")?;
    let parts = text.descendants().filter(|n| n.has_tag_name_of("p"));
    let mut lines: Vec<String> = parts.map(words).collect();
    if lines.is_empty() {
        lines.extend(said(text).into_iter().map(|(_, w)| w));
    }
    let title = lines.join(" ");
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

/// The titles of the axis with the names and of that with the numbers. One
/// with two axes of numbers has the first along the foot.
fn titles(area: Node) -> [Option<String>; 2] {
    let axes = |wanted: &[&str]| -> Vec<Node<'_, '_>> {
        let axes = elements(area).filter(|n| wanted.contains(&n.tag_name().name()));
        axes.collect()
    };
    let names = axes(&["catAx", "dateAx", "serAx"]);
    let numbers = axes(&["valAx"]);
    let at = |axis: &Node, places: [&str; 2]| {
        let at = child(*axis, "axPos").and_then(|p| attr(p, "val"));
        at.is_some_and(|at| places.contains(&at))
    };
    let foot = numbers
        .iter()
        .find(|a| names.is_empty() && at(a, ["b", "t"]));
    let along = names.first().or(foot);
    let up = match along {
        Some(foot) if names.is_empty() => numbers.iter().find(|a| *a != foot),
        _ => numbers.first(),
    };
    [along, up].map(|axis| child(*axis?, "title").and_then(title_of))
}

/// A row for each name along the axis.
fn beside(series: &[Series]) -> Vec<Vec<String>> {
    let most = series.iter().flat_map(|s| s.along.iter().chain(&s.values));
    let most = most.map(|(at, _)| at + 1).max().unwrap_or(0);
    let find = |points: &[(usize, String)], n: usize| {
        let found = points.iter().find(|(at, _)| *at == n);
        found.map(|(_, w)| w.clone())
    };
    let rows = (0..most).map(|n| {
        let name = series.iter().find_map(|s| find(&s.along, n));
        let mut row = vec![name.unwrap_or_else(|| (n + 1).to_string())];
        row.extend(
            series
                .iter()
                .map(|s| find(&s.values, n).unwrap_or_default()),
        );
        row
    });
    rows.collect()
}

/// A row for each point, whose numbers along the axis are those of its series.
fn scattered(series: &[Series]) -> Vec<Vec<String>> {
    let along: Vec<HashMap<usize, &str>> = series
        .iter()
        .map(|s| s.along.iter().map(|(at, w)| (*at, w.as_str())).collect())
        .collect();
    if along.windows(2).all(|w| w[0] == w[1]) {
        return beside(series);
    }
    let mut rows = Vec::new();
    for (n, s) in series.iter().enumerate() {
        for (at, value) in &s.values {
            let mut row = vec![String::new(); series.len() + 1];
            row[0] = (along[n].get(at)).map_or_else(|| (at + 1).to_string(), |w| (*w).into());
            row[n + 1].clone_from(value);
            rows.push(row);
        }
    }
    rows
}

/// A line of a CSV file.
fn line(cells: &[String]) -> String {
    let cell = |c: &String| match c.contains([',', '"', ';', '\n']) {
        true => format!("\"{}\"", c.replace('"', "\"\"")),
        false => c.clone(),
    };
    cells.iter().map(cell).collect::<Vec<_>>().join(",") + "\n"
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} and {last}", all.join(", ")),
    }
}

/// The words of SmartArt as lists in lists, from its `part` of the file.
/// Nothing where nobody wrote any.
pub(super) fn smart_art(part: &str) -> Option<Block> {
    let tree = Document::parse(part).ok()?;
    let model = tree.root_element();
    let points = elements(child(model, "ptLst")?).filter(|n| n.has_tag_name_of("pt"));
    let mut said: HashMap<&str, String> = HashMap::new();
    let mut top = None;
    for point in points {
        let id = attr(point, "modelId")?;
        match attr(point, "type") {
            Some("doc") => top = Some(id),
            None | Some("node" | "asst") => {
                // Each paragraph of a point is a line of its own.
                let text = child(point, "t");
                let lines = text.iter().flat_map(|t| elements(*t));
                let lines = lines.filter(|n| n.has_tag_name_of("p")).map(words);
                let lines = lines.collect::<Vec<_>>().join(" ");
                let lines = lines.split_whitespace().collect::<Vec<_>>().join(" ");
                said.insert(id, lines);
            }
            _ => {}
        }
    }
    let mut under: HashMap<&str, Vec<(usize, &str)>> = HashMap::new();
    for link in elements(child(model, "cxnLst")?) {
        if !matches!(attr(link, "type"), None | Some("parOf")) {
            continue;
        }
        let place = attr(link, "srcOrd").and_then(|o| o.parse().ok());
        if let (Some(from), Some(to)) = (attr(link, "srcId"), attr(link, "destId")) {
            under
                .entry(from)
                .or_default()
                .push((place.unwrap_or(0), to));
        }
    }
    under.values_mut().for_each(|points| points.sort_unstable());
    list_under(top?, &said, &under, 0, &mut 0)
}

fn list_under(
    point: &str,
    said: &HashMap<&str, String>,
    under: &HashMap<&str, Vec<(usize, &str)>>,
    level: usize,
    seen: &mut usize,
) -> Option<Block> {
    if level == MOST_LEVELS {
        return None;
    }
    let mut items = Vec::new();
    for (_, id) in under.get(point)? {
        *seen += 1;
        if *seen > MOST_ITEMS {
            break;
        }
        let words = said.get(id).filter(|w| !w.is_empty());
        let inside = list_under(id, said, under, level + 1, seen);
        let words = words.map(|w| Block::Paragraph(vec![Inline::Text(w.clone())]));
        let item: Vec<Block> = words.into_iter().chain(inside).collect();
        if !item.is_empty() {
            items.push(item);
        }
    }
    (!items.is_empty()).then(|| Block::List {
        start: None,
        form: Form::default(),
        loose: false,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_made_to_never_end_does() {
        let link = "<cxn srcId=\"1\" destId=\"1\" srcOrd=\"0\"/>".repeat(100);
        let part = format!(
            "<dataModel><ptLst><pt modelId=\"1\" type=\"doc\"/></ptLst><cxnLst>{link}</cxnLst></dataModel>"
        );
        assert!(smart_art(&part).is_none());
        let far = |at: u64| {
            format!(
                "<chartSpace><chart><plotArea><lineChart><ser><val><numRef><numCache><pt idx=\"0\"><v>1</v></pt><pt idx=\"{at}\"><v>2</v></pt></numCache></numRef></val></ser></lineChart></plotArea></chart></chartSpace>"
            )
        };
        assert_eq!(Chart::read(&far(u64::MAX)).unwrap().csv.lines().count(), 2);
        assert_eq!(Chart::read(&far(3)).unwrap().csv.lines().count(), 5);
    }

    #[test]
    fn a_number_is_as_a_person_would_write_it() {
        for (n, form, as_written) in [
            (0.1 + 0.2, "General", "0.3"),
            (1200.0, "#,##0", "1200"),
            (0.62, "0%", "0.62"),
            (-0.5, "General", "-0.5"),
            (1e-15, "General", "0.000000000000001"),
            (46385.0, "dd/mm/yyyy", "2026-12-29"),
            (46385.0, "yyyy", "2026"),
            (1.0, "d mmm yy", "1900-01-01"),
            // A colour, which has a "y" too.
            (3.0, "[Yellow]0", "3"),
        ] {
            assert_eq!(written(n, form), as_written, "{n} {form}");
        }
    }
}
