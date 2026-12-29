//! Live data (#27): what the document's CSV and JSON files hold, for
//! choosing from, and small drawings of the numbers, tables and charts a
//! document takes from them.
//!
//! The drawing itself is Typst's, by the functions in `quoin-data.typ`.
//! That file is copied into the document's folder on first use, so what
//! the editor shows, what the page shows and what any other Typst makes of
//! the document are the same.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use typst::diag::FileResult;
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, World};
use typst_layout::PagedDocument;

use quoin_source::{EACH_FUNCTION, LINES_FUNCTION};

use crate::{Compiler, QuoinWorld, project_file};

/// The live data functions, as put in a document's folder.
pub const DATA_LIBRARY: &str = include_str!("../typst/quoin-data.typ");

/// Where in it the functions for a copy of each row start, which documents
/// written before them do not have.
const LATER: [(&str, &str); 2] = [
    ("// Copies ---", EACH_FUNCTION),
    ("// Empty lines ---", LINES_FUNCTION),
];

/// `library`, a document's own, with the functions for a copy of each row
/// after it, or nothing when it has them.
pub fn with_each(library: &str) -> Option<String> {
    let mut out = library.trim_end().to_string();
    let starts = LATER.map(|(start, _)| DATA_LIBRARY.find(start));
    for (n, (_, function)) in LATER.iter().enumerate() {
        if !library.contains(&format!("#let {function}(")) {
            let end = starts.get(n + 1).copied().flatten();
            let part = &DATA_LIBRARY[starts[n]?..end.unwrap_or(DATA_LIBRARY.len())];
            out = format!("{out}\n\n{}", part.trim_end());
        }
    }
    (out != library.trim_end()).then(|| out + "\n")
}

/// The file they go in, at the top of the folder.
pub const DATA_FILE: &str = "quoin-data.typ";

/// The source a drawing is compiled from. It is never on disk.
const DRAWING_FILE: &str = "quoin-drawing.typ";

/// The biggest data file Quoin reads to choose from. Typst itself reads
/// any size.
const MOST_BYTES: u64 = 16 * 1024 * 1024;

/// How many rows of a table are passed on to choose from.
const MOST_ROWS: usize = 500;

/// How many tables and single values of a JSON file are listed.
const MOST_PLACES: usize = 200;

/// The most characters of a cell to show.
const MOST_TEXT: usize = 80;

/// A data file in the document's folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataFile {
    /// Relative to the folder.
    pub file: String,
    /// The tables in it: one in a CSV file, any number in JSON.
    pub tables: Vec<DataTable>,
    /// Single numbers and words in a JSON file.
    pub values: Vec<DataValue>,
    /// Why it cannot be used, when it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataTable {
    /// The way to it inside a JSON file; empty for the whole file.
    pub at: Vec<String>,
    pub columns: Vec<DataColumn>,
    /// The first rows, as text.
    pub rows: Vec<Vec<String>>,
    /// How many rows there are in all.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataColumn {
    pub name: String,
    /// Whether every filled cell is a number, so it can be drawn.
    pub numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataValue {
    pub at: Vec<String>,
    pub text: String,
}

/// Whether live data can come from this file.
pub fn is_data(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    [".csv", ".tsv", ".json"].iter().any(|e| lower.ends_with(e))
}

pub(crate) fn is_json(file: &str) -> bool {
    file.to_ascii_lowercase().ends_with(".json")
}

/// Reads the data file `file` in the folder `root`.
pub fn read(root: &Path, file: &str) -> DataFile {
    let mut out = DataFile {
        file: file.to_string(),
        tables: Vec::new(),
        values: Vec::new(),
        problem: None,
    };
    let path = root.join(file);
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > MOST_BYTES {
        out.problem = Some("It is too big to list here. Use it from the Typst view.".into());
        return out;
    }
    let result = crate::read_bytes(root, file)
        .map_err(|_| "It could not be read.".to_string())
        .and_then(|bytes| {
            String::from_utf8(bytes).map_err(|_| {
                "It is not saved as UTF-8 text. Save it again as “CSV UTF-8”.".to_string()
            })
        })
        .and_then(|text| {
            if is_json(file) {
                read_json(&text, &mut out)
            } else {
                csv_rows(file, &text)
                    .map(|(names, rows)| out.tables.push(table(Vec::new(), names, &rows)))
            }
        });
    if let Err(problem) = result {
        out.problem = Some(problem);
    } else if out.tables.is_empty() && out.values.is_empty() {
        out.problem = Some("There is nothing in it yet.".into());
    }
    out
}

fn short(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MOST_TEXT {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MOST_TEXT - 1).collect();
    out.push('…');
    out
}

/// Empty, or one of the ways files say "no value". As `_blank` in
/// `quoin-data.typ`.
fn blank(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "" | "na" | "n/a" | "nan" | "null" | "-" | "." | ".."
    )
}

/// Whether text reads as a number: 1,234.5, 62% or £1,200. As `_number` in
/// `quoin-data.typ`.
fn numeric(text: &str) -> bool {
    let s = text.trim().replace('\u{2212}', "-");
    let s = s.strip_prefix(['-', '+']).unwrap_or(&s);
    let s = s.strip_prefix(['£', '$', '€']).unwrap_or(s);
    let s = s.strip_suffix('%').unwrap_or(s).trim_end();
    let (s, power) = match s.split_once(['e', 'E']) {
        Some((s, p)) => (s, Some(p.strip_prefix(['-', '+']).unwrap_or(p))),
        None => (s, None),
    };
    let (whole, part) = match s.split_once('.') {
        Some((w, p)) => (w, Some(p)),
        None => (s, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or("");
    let rest: Vec<&str> = groups.collect();
    let whole_ok = if rest.is_empty() {
        first.is_empty() || digits(first)
    } else {
        digits(first) && first.len() <= 3 && rest.iter().all(|g| digits(g) && g.len() == 3)
    };
    whole_ok
        && part.is_none_or(digits)
        && power.is_none_or(digits)
        && !(whole.is_empty() && part.is_none())
}

fn table(at: Vec<String>, names: Vec<String>, rows: &[Vec<String>]) -> DataTable {
    let columns = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let mut filled = rows
                .iter()
                .filter_map(|r| r.get(i))
                .filter(|v| !blank(v))
                .peekable();
            DataColumn {
                name,
                numeric: filled.peek().is_some() && filled.all(|v| numeric(v)),
            }
        })
        .collect();
    DataTable {
        at,
        columns,
        rows: rows
            .iter()
            .take(MOST_ROWS)
            .map(|r| r.iter().map(|v| short(v)).collect())
            .collect(),
        count: rows.len(),
    }
}

/// The names and rows of a CSV or TSV file.
pub(crate) fn csv_rows(file: &str, text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let first = text.lines().next().unwrap_or("");
    let delimiter = if file.to_ascii_lowercase().ends_with(".tsv") {
        b'\t'
    } else if first.contains(';') && !first.contains(',') {
        b';'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| match e.kind() {
            csv::ErrorKind::UnequalLengths {
                pos,
                expected_len,
                len,
            } => format!(
                "Row {} has {len} cells where the first has {expected_len}.",
                pos.as_ref().map_or(0, |p| p.record() + 1)
            ),
            _ => "It is not a table of comma-separated values.".to_string(),
        })?;
        rows.push(record.iter().map(str::to_string).collect::<Vec<_>>());
    }
    if rows.is_empty() {
        return Err("There is nothing in it yet.".into());
    }
    let names = rows
        .remove(0)
        .iter()
        .map(|n| n.trim().to_string())
        .collect();
    Ok((names, rows))
}

/// A single JSON value as text, or nothing for a list or a record.
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some(String::new()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        Value::Array(_) | Value::Object(_) => None,
    }
}

/// `v` as a table, if it is one: a list of records, a list of lists with
/// the names first, or a record of columns. As `_table` in
/// `quoin-data.typ`.
pub(crate) fn as_table(v: &Value) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    match v {
        Value::Array(items) if !items.is_empty() => {
            if items.iter().all(Value::is_object) {
                let mut names: Vec<String> = Vec::new();
                for r in items.iter().filter_map(Value::as_object) {
                    for k in r.keys() {
                        if !names.contains(k) {
                            names.push(k.clone());
                        }
                    }
                }
                let rows = items
                    .iter()
                    .map(|r| {
                        names
                            .iter()
                            .map(|n| r.get(n).map_or(Some(String::new()), scalar))
                            .collect::<Option<Vec<_>>>()
                    })
                    .collect::<Option<Vec<_>>>()?;
                return Some((names, rows));
            }
            let mut rows = items
                .iter()
                .map(|r| r.as_array()?.iter().map(scalar).collect::<Option<Vec<_>>>())
                .collect::<Option<Vec<_>>>()?;
            let names = rows.remove(0);
            Some((names, rows))
        }
        Value::Object(columns) if !columns.is_empty() => {
            let columns: Vec<(&String, &Vec<Value>)> = columns
                .iter()
                .map(|(k, v)| Some((k, v.as_array()?)))
                .collect::<Option<_>>()?;
            let longest = columns.iter().map(|(_, v)| v.len()).max()?;
            let rows = (0..longest)
                .map(|i| {
                    columns
                        .iter()
                        .map(|(_, v)| v.get(i).map_or(Some(String::new()), scalar))
                        .collect::<Option<Vec<_>>>()
                })
                .collect::<Option<Vec<_>>>()?;
            Some((columns.into_iter().map(|(k, _)| k.clone()).collect(), rows))
        }
        _ => None,
    }
}

fn read_json(text: &str, out: &mut DataFile) -> Result<(), String> {
    fn walk(v: &Value, at: &mut Vec<String>, out: &mut DataFile) {
        if out.tables.len() + out.values.len() >= MOST_PLACES || at.len() > 8 {
            return;
        }
        if let Some((names, rows)) = as_table(v) {
            out.tables.push(table(at.clone(), names, &rows));
            return;
        }
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    at.push(k.clone());
                    walk(v, at, out);
                    at.pop();
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    // Items count from 1, as rows do.
                    at.push((i + 1).to_string());
                    walk(v, at, out);
                    at.pop();
                }
            }
            v => {
                if let Some(text) = scalar(v).filter(|t| !blank(t) && !at.is_empty()) {
                    out.values.push(DataValue {
                        at: at.clone(),
                        text: short(&text),
                    });
                }
            }
        }
    }
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("It is not JSON: line {} has a mistake in it.", e.line()))?;
    walk(&value, &mut Vec::new(), out);
    Ok(())
}

/// A number, table or chart drawn on its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataDrawing {
    /// Its words: all of a number, or everything written on a chart.
    pub text: String,
    /// The drawing, left out for a number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
    /// Size in points.
    pub width: f64,
    pub height: f64,
    /// Why there is nothing to draw, when there is not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The document's world, compiling one drawing in place of its main file.
pub(crate) struct DrawingWorld<'a> {
    pub(crate) world: &'a QuoinWorld,
    pub(crate) main: Source,
    /// The live data functions, for a folder that has no copy yet.
    pub(crate) library: Option<Source>,
    /// It is set as a web page, and not drawn.
    pub(crate) web: bool,
}

impl World for DrawingWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        match self.web {
            true => &self.world.libraries.html,
            false => self.world.library(),
        }
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.world.book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            return Ok(self.main.clone());
        }
        match &self.library {
            Some(library) if id == library.id() => Ok(library.clone()),
            _ => self.world.source(id),
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.world.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.world.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.world.today(offset)
    }
}

/// What a live data function said was wrong, without Typst's preamble.
pub(crate) fn plain_message(message: &str) -> String {
    let said = message
        .strip_prefix("assertion failed: ")
        .or_else(|| message.strip_prefix("panicked with: "))
        .unwrap_or(message);
    // A panic's message comes with its quotes.
    match said.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        Some(inner) if message.starts_with("panicked") => inner.replace("\\\"", "\""),
        _ => said.to_string(),
    }
}

impl Compiler {
    /// Draws each live data call, such as `data-value("/a.json", "n")`, as
    /// the page would now, tables and charts `width` points wide.
    pub fn draw_data(&self, calls: &[String], width: f64) -> Vec<DataDrawing> {
        let library_id = project_file(DATA_FILE).expect("a plain name");
        let library = match self.world.source(library_id) {
            Err(_) => Some(DATA_LIBRARY.to_string()),
            Ok(source) if calls.iter().any(|c| c.starts_with(EACH_FUNCTION)) => {
                with_each(source.text())
            }
            Ok(_) => None,
        };
        let library = library.map(|text| Source::new(library_id, text));
        calls
            .iter()
            .map(|call| self.draw_one(call, width, library.clone()))
            .collect()
    }

    fn draw_one(&self, call: &str, width: f64, library: Option<Source>) -> DataDrawing {
        let inline = call.starts_with("data-value") || call.starts_with(EACH_FUNCTION);
        let page_width = if inline {
            "auto".to_string()
        } else {
            format!("{}pt", width.clamp(72.0, 2000.0))
        };
        let main = Source::new(
            project_file(DRAWING_FILE).expect("a plain name"),
            format!(
                "#import \"/{DATA_FILE}\": *\n#set page(width: {page_width}, height: auto, margin: 1pt, fill: none)\n#{call}"
            ),
        );
        let world = DrawingWorld {
            world: &self.world,
            main,
            library,
            web: false,
        };
        let mut out = DataDrawing {
            text: String::new(),
            svg: None,
            width: 0.0,
            height: 0.0,
            problem: None,
        };
        match typst::compile::<PagedDocument>(&world).output {
            Ok(document) => {
                if let Some(page) = document.pages().first() {
                    text_of(&page.frame, &mut out.text, if inline { "" } else { " " });
                    out.width = page.frame.width().to_pt();
                    out.height = page.frame.height().to_pt();
                    if !inline {
                        out.svg = Some(typst_svg::svg(page, &typst_svg::SvgOptions::default()));
                    }
                }
            }
            Err(errors) => {
                out.problem = Some(
                    errors
                        .first()
                        .map(|e| plain_message(&e.message))
                        .unwrap_or_default(),
                );
            }
        }
        out
    }
}

fn text_of(frame: &Frame, out: &mut String, between: &str) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => text_of(&group.frame, out, between),
            FrameItem::Text(text) => {
                if !out.is_empty() {
                    out.push_str(between);
                }
                out.push_str(&text.text);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_files_write_them() {
        for yes in [
            "1",
            "-1.5",
            "+2",
            "1,234,567.8",
            "62%",
            "62 %",
            "£1,200",
            "−3",
            ".5",
            "1e-3",
        ] {
            assert!(numeric(yes), "{yes}");
        }
        for no in [
            "",
            "a",
            "1,23",
            "12 34",
            "1.2.3",
            "-",
            "%",
            "e3",
            "2025-01-02",
        ] {
            assert!(!numeric(no), "{no}");
        }
    }

    #[test]
    fn a_message_loses_typsts_preamble() {
        assert_eq!(plain_message("assertion failed: No row"), "No row");
        assert_eq!(
            plain_message(r#"panicked with: "\"n\" is not in a.json""#),
            "\"n\" is not in a.json"
        );
        assert_eq!(plain_message("file not found"), "file not found");
    }
}
