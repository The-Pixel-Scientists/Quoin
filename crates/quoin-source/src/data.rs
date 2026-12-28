//! Live data (#27): numbers, tables and charts the page reads from a CSV
//! or JSON file in the document's folder.
//!
//! In the source each is a call to a function in `quoin-data.typ`, a plain
//! Typst file kept in the document's folder, so the document compiles
//! without Quoin. This module writes those calls from what the person
//! chose, reads them back so they can be changed, and puts them, and the
//! import they need, in the right place.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use typst_syntax::ast::{self, Expr};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::wide::UNCOUNTED;
use crate::{
    Block, BlockKind, Document, EditError, Patch, callee_name, escape_text, is_item, joins_call,
    mark_at_start, string_literal,
};

/// The Typst file that holds the live data functions, at the top of the
/// document's folder.
pub const DATA_FILE: &str = "quoin-data.typ";

/// The functions in it, which the editor owns.
pub const DATA_FUNCTIONS: &[&str] = &["data-value", "data-table", "data-chart"];

/// The one for a document of which there is a copy for each row of a file.
/// It came later, so a document has it only once it is used.
pub const EACH_FUNCTION: &str = "data-each";

/// The one that takes out a line whose cells are all empty (#451), and the
/// rule that has it do so.
pub const LINES_FUNCTION: &str = "data-lines";
const LINES_RULE: &str = "#show par: data-lines";

/// The kinds of chart `data-chart` draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Column,
    Bar,
    Line,
    Points,
}

impl ChartKind {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Column, "column"),
        (Self::Bar, "bar"),
        (Self::Line, "line"),
        (Self::Points, "points"),
    ];

    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(k, _)| *k == self)
            .expect("listed")
            .1
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(k, _)| *k)
    }
}

/// A row of a table: its number, from 1 under the header, or what its
/// first column says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Row {
    Number(u32),
    Name(String),
}

/// How numbers are written. Nothing set writes them as the file does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NumberStyle {
    /// Decimal places.
    pub digits: Option<u32>,
    /// Writes 0.62 as 62%.
    pub percent: bool,
    /// What goes between thousands, such as a comma.
    pub thousands: Option<String>,
}

/// One use of live data, as the person chose it.
///
/// `file` is relative to the document's folder. `at` leads to the table
/// inside a JSON file, one name per step; empty for the whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DataItem {
    /// One number or word in a JSON file, at `at`.
    Value {
        file: String,
        at: Vec<String>,
        #[serde(flatten)]
        style: NumberStyle,
    },
    /// One cell of a table.
    Cell {
        file: String,
        #[serde(default)]
        at: Vec<String>,
        column: String,
        row: Row,
        #[serde(flatten)]
        style: NumberStyle,
    },
    /// What each copy's own row of a table says, as a name in a letter.
    Each {
        file: String,
        #[serde(default)]
        at: Vec<String>,
        column: String,
        #[serde(flatten)]
        style: NumberStyle,
    },
    Table {
        file: String,
        #[serde(default)]
        at: Vec<String>,
        /// Which columns, in order; none for all of them.
        #[serde(default)]
        columns: Option<Vec<String>>,
        /// What to call them; none for the file's own names.
        #[serde(default)]
        headings: Option<Vec<String>>,
        /// How many rows at most.
        #[serde(default)]
        rows: Option<u32>,
        #[serde(flatten)]
        style: NumberStyle,
    },
    Chart {
        file: String,
        #[serde(default)]
        at: Vec<String>,
        kind: ChartKind,
        x: String,
        y: Vec<String>,
        /// What the key calls each of `y`; none for the file's own names.
        #[serde(default)]
        names: Option<Vec<String>>,
        #[serde(default)]
        x_title: Option<String>,
        #[serde(default)]
        y_title: Option<String>,
        #[serde(flatten)]
        style: NumberStyle,
    },
}

/// A use of live data in the document, for the editor to draw and change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataUse {
    /// The call, without a `#` before it.
    pub range: Range<usize>,
    /// The call as written.
    pub source: String,
    /// What it asks for, or nothing when it is written in a way the
    /// dialog could not write back, such as with a variable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<DataItem>,
}

/// `("a", "b")`, or `("a",)` for one.
fn string_array(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|s| string_literal(s)).collect();
    match items.as_slice() {
        [one] => format!("({one},)"),
        _ => format!("({})", items.join(", ")),
    }
}

/// A path into a JSON file: `"waves.2.n"`, or an array when a name has a
/// dot in it.
fn path_literal(at: &[String]) -> String {
    if at.iter().any(|s| s.contains('.') || s.is_empty()) {
        string_array(at)
    } else {
        string_literal(&at.join("."))
    }
}

/// The arguments a [`DataItem`] can hold. Any others a person wrote by
/// hand, such as a chart's height, are kept when the dialog changes a call.
const KNOWN: &[&str] = &[
    "column",
    "row",
    "columns",
    "headings",
    "rows",
    "kind",
    "x",
    "y",
    "names",
    "x-title",
    "y-title",
    "at",
    "digits",
    "percent",
    "thousands",
];

impl DataItem {
    fn callee(&self) -> &'static str {
        match self {
            Self::Value { .. } | Self::Cell { .. } => "data-value",
            Self::Each { .. } => EACH_FUNCTION,
            Self::Table { .. } => "data-table",
            Self::Chart { .. } => "data-chart",
        }
    }

    /// Whether it is a block of its own rather than words in a sentence.
    pub fn is_block(&self) -> bool {
        matches!(self, Self::Table { .. } | Self::Chart { .. })
    }

    /// The call as Typst, without a `#`. `kept` are further arguments,
    /// already written, to put at the end.
    fn call(&self, kept: &[String]) -> String {
        let mut args: Vec<String> = Vec::new();
        let named = |args: &mut Vec<String>, name: &str, value: String| {
            args.push(format!("{name}: {value}"));
        };
        let strings = |args: &mut Vec<String>, name: &str, items: &Option<Vec<String>>| {
            if let Some(items) = items {
                args.push(format!("{name}: {}", string_array(items)));
            }
        };
        let (Self::Value { file, .. }
        | Self::Cell { file, .. }
        | Self::Each { file, .. }
        | Self::Table { file, .. }
        | Self::Chart { file, .. }) = self;
        // From the folder's top, so it reads the same from any chapter.
        args.push(string_literal(&format!(
            "/{}",
            file.trim_start_matches('/')
        )));
        let style = match self {
            Self::Value { at, style, .. } => {
                args.push(path_literal(at));
                style
            }
            Self::Cell {
                at,
                column,
                row,
                style,
                ..
            } => {
                if !at.is_empty() {
                    args.push(path_literal(at));
                }
                let row = match row {
                    Row::Number(n) => n.to_string(),
                    Row::Name(s) => string_literal(s),
                };
                named(&mut args, "row", row);
                named(&mut args, "column", string_literal(column));
                style
            }
            Self::Each {
                at, column, style, ..
            } => {
                args.push(string_literal(column));
                if !at.is_empty() {
                    named(&mut args, "at", path_literal(at));
                }
                style
            }
            Self::Table {
                at,
                columns,
                headings,
                rows,
                style,
                ..
            } => {
                if !at.is_empty() {
                    named(&mut args, "at", path_literal(at));
                }
                strings(&mut args, "columns", columns);
                strings(&mut args, "headings", headings);
                if let Some(rows) = rows {
                    named(&mut args, "rows", rows.to_string());
                }
                style
            }
            Self::Chart {
                at,
                kind,
                x,
                y,
                names,
                x_title,
                y_title,
                style,
                ..
            } => {
                if !at.is_empty() {
                    named(&mut args, "at", path_literal(at));
                }
                named(&mut args, "kind", string_literal(kind.name()));
                named(&mut args, "x", string_literal(x));
                let y = match y.as_slice() {
                    [one] => string_literal(one),
                    many => string_array(many),
                };
                named(&mut args, "y", y);
                strings(&mut args, "names", names);
                for (name, title) in [("x-title", x_title), ("y-title", y_title)] {
                    if let Some(title) = title {
                        named(&mut args, name, string_literal(title));
                    }
                }
                style
            }
        };
        if let Some(digits) = style.digits {
            named(&mut args, "digits", digits.to_string());
        }
        if style.percent {
            named(&mut args, "percent", "true".into());
        }
        // Charts always write thousands with a comma.
        if let Some(thousands) = &style.thousands
            && !matches!(self, Self::Chart { .. })
        {
            named(&mut args, "thousands", string_literal(thousands));
        }
        args.extend(kept.iter().cloned());
        format!("{}({})", self.callee(), args.join(", "))
    }

    /// The call as Typst, without a `#`: `data-value("/data/n.json", "n")`.
    pub fn to_call(&self) -> String {
        self.call(&[])
    }

    /// What the call at `node` asks for.
    fn read(node: &SyntaxNode) -> Option<Self> {
        let call = node.cast::<ast::FuncCall>()?;
        let Expr::Ident(callee) = call.callee() else {
            return None;
        };
        let mut positional = Vec::new();
        let mut named = Vec::new();
        for arg in call.args().items() {
            match arg {
                ast::Arg::Pos(e) => positional.push(e),
                ast::Arg::Named(n) => named.push((n.name().get().to_string(), n.expr())),
                ast::Arg::Spread(_) => return None,
            }
        }
        // `None` inside means the argument is there and unreadable.
        let find = |name: &str| {
            named
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, e)| *e)
                .filter(|e| !matches!(e, Expr::Auto(_) | Expr::None(_)))
        };
        let string = |name: &str| find(name).map(text_of).map_or(Some(None), |t| t.map(Some));
        let strings = |name: &str| find(name).map(texts_of).map_or(Some(None), |t| t.map(Some));
        let number = |name: &str| find(name).map(count_of).map_or(Some(None), |t| t.map(Some));
        let style = NumberStyle {
            digits: number("digits")?,
            percent: match find("percent") {
                None => false,
                Some(Expr::Bool(b)) => b.get(),
                Some(_) => return None,
            },
            thousands: string("thousands")?,
        };
        let mut positional = positional.into_iter();
        let file = text_of(positional.next()?)?
            .trim_start_matches('/')
            .to_string();
        let place = positional.next();
        if positional.next().is_some() {
            return None;
        }
        let steps = |e: Option<Expr>| -> Option<Vec<String>> {
            match e {
                None => Some(Vec::new()),
                Some(Expr::Str(s)) => Some(s.get().split('.').map(str::to_string).collect()),
                Some(e) => texts_of(e),
            }
        };
        Some(match callee.get().as_str() {
            "data-value" => {
                let at = steps(place)?;
                match (string("column")?, find("row")) {
                    (None, None) => Self::Value { file, at, style },
                    (Some(column), Some(row)) => Self::Cell {
                        file,
                        at,
                        column,
                        row: match row {
                            Expr::Str(s) => Row::Name(s.get().to_string()),
                            e => Row::Number(count_of(e)?),
                        },
                        style,
                    },
                    _ => return None,
                }
            }
            EACH_FUNCTION => Self::Each {
                file,
                at: steps(find("at"))?,
                column: text_of(place?)?,
                style,
            },
            "data-table" if place.is_none() => Self::Table {
                file,
                at: steps(find("at"))?,
                columns: strings("columns")?,
                headings: strings("headings")?,
                rows: number("rows")?,
                style,
            },
            "data-chart" if place.is_none() => Self::Chart {
                file,
                at: steps(find("at"))?,
                kind: match string("kind")? {
                    None => ChartKind::Column,
                    Some(name) => ChartKind::from_name(&name)?,
                },
                x: string("x")??,
                y: strings("y")??,
                names: strings("names")?,
                x_title: string("x-title")?,
                y_title: string("y-title")?,
                style,
            },
            _ => return None,
        })
    }
}

fn text_of(e: Expr) -> Option<String> {
    match e {
        Expr::Str(s) => Some(s.get().to_string()),
        _ => None,
    }
}

/// A string, or an array of them.
fn texts_of(e: Expr) -> Option<Vec<String>> {
    match e {
        Expr::Str(s) => Some(vec![s.get().to_string()]),
        Expr::Parenthesized(p) => texts_of(p.expr()),
        Expr::Array(a) => a
            .items()
            .map(|i| match i {
                ast::ArrayItem::Pos(e) => text_of(e),
                ast::ArrayItem::Spread(_) => None,
            })
            .collect(),
        _ => None,
    }
}

fn count_of(e: Expr) -> Option<u32> {
    match e {
        Expr::Int(i) => u32::try_from(i.get()).ok(),
        _ => None,
    }
}

/// Where a new block may go.
pub(crate) enum Spot {
    /// Splitting the text here is safe: it is plain text in a paragraph.
    Split(Range<usize>),
    /// After the block that ends here.
    After(usize),
    /// In a blank line the editor shows as an empty paragraph.
    Blank(Range<usize>),
}

impl Document {
    /// Every use of live data, in source order.
    pub fn data_uses(&self) -> Vec<DataUse> {
        let mut out = Vec::new();
        let mut stack = vec![LinkedNode::new(self.src.root())];
        while let Some(node) = stack.pop() {
            if data_call(node.get()) {
                out.push(DataUse {
                    range: node.range(),
                    source: self.source()[node.range()].to_string(),
                    item: DataItem::read(node.get()),
                });
                continue;
            }
            let mut kids: Vec<_> = node.children().collect();
            kids.reverse();
            stack.extend(kids);
        }
        out
    }

    /// Patch to put `item` at byte `at`. A value goes into the sentence
    /// there; a table or chart becomes a figure of its own, with `caption`
    /// and, for a chart, `alt`: what it shows, for people who cannot see
    /// it. The file needs [`Document::import_data`] as well.
    pub fn insert_data(
        &self,
        at: usize,
        item: &DataItem,
        caption: &str,
        alt: &str,
    ) -> Result<Patch, EditError> {
        if item.is_block() {
            let mut figure = format!("#figure(\n  {}", item.to_call());
            let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
            if caption.is_empty() {
                figure.push_str(&format!(",\n  {UNCOUNTED}"));
            } else {
                let words = escape_text(&caption, Some('['), Some(']'));
                figure.push_str(&format!(",\n  caption: [{words}]"));
            }
            if matches!(item, DataItem::Chart { .. }) && !alt.trim().is_empty() {
                figure.push_str(&format!(",\n  alt: {}", string_literal(alt.trim())));
            }
            figure.push_str(",\n)");
            return self.insert_block(at, &figure);
        }
        self.insert_code(at, &item.to_call())
    }

    /// Patch to put the call `call` into the text at `at`.
    pub(crate) fn insert_code(&self, at: usize, call: &str) -> Result<Patch, EditError> {
        let s = self.source();
        if let Spot::Blank(blank) = self.spot(at)? {
            return Ok(self.in_blank(&blank, at, &format!("#{call}")));
        }
        let block = self.owned_block_for(&(at..at))?;
        if matches!(block.kind, BlockKind::Break | BlockKind::Comment) {
            return Err(EditError::WrongKind);
        }
        if !s.is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        let runs_on = joins_call(&s[at..]);
        let apart = if self.after_backslash(at) { " " } else { "" };
        Ok(Patch {
            range: at..at,
            text: format!("{apart}#{call}{}", if runs_on { ";" } else { "" }),
        })
    }

    /// Patch to change the live data call at `call` (as
    /// [`Document::data_uses`] gives it) to ask for `item`. Arguments the
    /// dialog does not know are kept while the function stays the same.
    pub fn replace_data(&self, call: Range<usize>, item: &DataItem) -> Result<Patch, EditError> {
        let root = LinkedNode::new(self.src.root());
        let node = find_call(&root, &call).ok_or(EditError::WrongKind)?;
        if !data_call(node.get()) {
            return Err(EditError::WrongKind);
        }
        // A chart's height means nothing to a table, which would refuse it.
        let same = node
            .children()
            .next()
            .and_then(|c| callee_name(c.get()))
            .as_deref()
            == Some(item.callee());
        let kept: Vec<String> = node
            .children()
            .filter(|c| same && c.kind() == SyntaxKind::Args)
            .flat_map(|args| args.children().collect::<Vec<_>>())
            .filter(|a| a.kind() == SyntaxKind::Named)
            .filter(|a| {
                a.get()
                    .cast::<ast::Named>()
                    .is_some_and(|n| !KNOWN.contains(&n.name().get().as_str()))
            })
            .map(|a| self.source()[a.range()].to_string())
            .collect();
        Ok(Patch {
            range: call,
            text: item.call(&kept),
        })
    }

    /// Patch to import the live data functions, with the one for copies
    /// where there is one for `each` row, or nothing when the file already
    /// does. Apply it with [`Document::apply_locked`]: it may change an
    /// import that is there.
    pub fn import_data(&self, each: bool) -> Option<Patch> {
        let functions: Vec<&str> = DATA_FUNCTIONS
            .iter()
            .copied()
            .chain(
                each.then_some([EACH_FUNCTION, LINES_FUNCTION])
                    .into_iter()
                    .flatten(),
            )
            .collect();
        self.import_names(DATA_FILE, &functions)
    }

    /// Patch that has no gap where a line has only empty cells on it, or
    /// nothing where the document says so already, or cannot. The import has
    /// to be there. Apply it with [`Document::apply_locked`].
    pub fn close_empty_lines(&self) -> Option<Patch> {
        let text = self.source();
        if text.contains(LINES_RULE) {
            return None;
        }
        let root = LinkedNode::new(self.src.root());
        let import = root.children().find(|n| {
            n.kind() == SyntaxKind::ModuleImport && text[n.range()].contains(LINES_FUNCTION)
        })?;
        let end = import.range().end;
        let block = self.blocks.iter().find(|b| b.range.contains(&(end - 1)))?;
        let (before, after) = text[block.range.clone()].split_at(end - block.range.start);
        Some(Patch {
            range: block.range.clone(),
            text: format!("{before}\n{LINES_RULE}{after}"),
        })
    }

    /// Patch to import `functions` from `file` at the top of the document's
    /// folder, or nothing when the file already has them all. A `*` alone
    /// is all that is in it.
    pub fn import_names(&self, file: &str, functions: &[&str]) -> Option<Patch> {
        let root = LinkedNode::new(self.src.root());
        let ours = root.children().find(|n| {
            n.get()
                .cast::<ast::ModuleImport>()
                .is_some_and(|i| match i.source() {
                    Expr::Str(s) => s.get().rsplit('/').next() == Some(file),
                    _ => false,
                })
        });
        if let Some(node) = ours.filter(|_| functions != ["*"]) {
            let import = node.get().cast::<ast::ModuleImport>()?;
            let have: Vec<String> = match import.imports() {
                // `*` brings everything in.
                Some(ast::Imports::Wildcard) => return None,
                Some(ast::Imports::Items(items)) => items
                    .iter()
                    .map(|i| i.bound_name().get().to_string())
                    .collect(),
                None => Vec::new(),
            };
            let missing: Vec<&str> = functions
                .iter()
                .copied()
                .filter(|f| !have.iter().any(|h| h == f))
                .collect();
            if missing.is_empty() {
                return None;
            }
            // Locked source changes only whole blocks at a time.
            let block = self
                .blocks
                .iter()
                .find(|b| b.range.contains(&node.range().start))?;
            let items = node
                .children()
                .find(|c| c.kind() == SyntaxKind::ImportItems)
                .map(|c| c.range().end);
            let text = self.source();
            let (at, added) = match items {
                Some(end) => {
                    let list = text[..end].trim_end();
                    let comma = if list.ends_with(',') { " " } else { ", " };
                    (list.len(), format!("{comma}{}", missing.join(", ")))
                }
                None => (node.range().end, format!(": {}", missing.join(", "))),
            };
            return Some(Patch {
                range: block.range.clone(),
                text: format!(
                    "{}{added}{}",
                    &text[block.range.start..at],
                    &text[at..block.range.end]
                ),
            });
        }
        // At the top, under any comments there, so it comes before a use.
        let first = self
            .blocks
            .iter()
            .find(|b| !matches!(b.kind, BlockKind::Comment | BlockKind::Break));
        let at = first.map_or(self.source().len(), |b| b.range.start);
        let code_next = first.is_some_and(|b| b.kind == BlockKind::Locked);
        // A package is not in the folder.
        let from = if file.starts_with('@') { "" } else { "/" };
        Some(Patch {
            range: at..at,
            text: format!(
                "#import \"{from}{file}\": {}{}",
                functions.join(", "),
                if code_next { "\n" } else { "\n\n" }
            ),
        })
    }

    /// Patch to put `markup`, Typst for a block such as a figure, at byte
    /// `at` as a block of its own. In a paragraph the text splits around
    /// it; in anything that cannot split (a heading, a list, a table, bold
    /// text) it goes after the whole block.
    pub fn insert_block(&self, at: usize, markup: &str) -> Result<Patch, EditError> {
        let s = self.source();
        let at = self.past_label(at);
        if let Some(range) = self.empty_dressed(at) {
            let text = markup.to_string();
            return Ok(Patch { range, text });
        }
        match self.spot(at)? {
            Spot::Blank(blank) => Ok(self.not_set_in(self.in_blank(&blank, at, markup))),
            Spot::Split(paragraph) => {
                let bytes = s.as_bytes();
                let space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
                // A word is never cut in two: a picture let go of over one
                // goes after it.
                let wordy = |c: char| c.is_alphanumeric();
                let at = match s[paragraph.start..at].ends_with(wordy) {
                    true => {
                        let mut rest = &s[at..paragraph.end];
                        loop {
                            rest = rest.trim_start_matches(wordy);
                            // "don't" is one word.
                            match rest.strip_prefix(['\'', '’']) {
                                Some(more) if more.starts_with(wordy) => rest = more,
                                _ => break paragraph.end - rest.len(),
                            }
                        }
                    }
                    false => at,
                };
                let mut start = at;
                while start > paragraph.start && space(bytes[start - 1]) {
                    start -= 1;
                }
                let mut end = at;
                while end < paragraph.end && space(bytes[end]) {
                    end += 1;
                }
                if start == paragraph.start {
                    // At the start of a paragraph the block goes before it.
                    return Ok(self.not_set_in(Patch {
                        range: start..end,
                        text: format!("{markup}\n\n"),
                    }));
                }
                if end == paragraph.end {
                    return Ok(self.after(paragraph.end, markup));
                }
                // The rest now starts a paragraph, and stays words.
                let mark = mark_at_start(&s[end..paragraph.end]);
                let kept = mark.map_or(String::new(), |at| format!("{}\\", &s[end..end + at]));
                Ok(Patch {
                    range: start..end + mark.unwrap_or(0),
                    text: format!("\n\n{markup}\n\n{kept}"),
                })
            }
            Spot::After(end) => Ok(self.after(end, markup)),
        }
    }

    /// `patch`, which puts a block at the start of a line, without the spaces
    /// before it there: once the paragraph above is made an item, they would
    /// have the block in that item.
    fn not_set_in(&self, patch: Patch) -> Patch {
        let before = &self.source()[..patch.range.start];
        let start = before.trim_end_matches([' ', '\t']).len();
        let above = self.blocks().iter().rev();
        let mut above = above.skip_while(|b| b.range.start >= start || b.kind == BlockKind::Break);
        let item = above.next().is_some_and(|b| is_item(&b.kind));
        if item || !(start == 0 || before[..start].ends_with('\n')) {
            return patch;
        }
        Patch {
            range: start..patch.range.end,
            ..patch
        }
    }

    /// The paragraph at `at` where it is in the middle or has a style, and no
    /// words yet, as Enter leaves one. What goes there takes its place.
    pub(crate) fn empty_dressed(&self, at: usize) -> Option<Range<usize>> {
        let holds = |b: &Block| b.range.start < at && at < b.range.end;
        let block = self.blocks().iter().position(holds)?;
        if self.title_words(block).is_some() {
            return None;
        }
        let (words, only) = self.words_held(block)?;
        let empty = only && self.source()[words].trim().is_empty();
        empty.then(|| self.blocks()[block].range.clone())
    }

    /// `markup` in a blank line, kept apart from what follows it.
    fn in_blank(&self, blank: &Range<usize>, at: usize, markup: &str) -> Patch {
        let s = self.source();
        let mut text = markup.to_string();
        if blank.end < s.len() {
            for _ in s[at..blank.end].matches('\n').count()..2 {
                text.push('\n');
            }
        }
        Patch {
            range: at..at,
            text,
        }
    }

    /// `markup` as a block after the one that ends at `end`.
    fn after(&self, end: usize, markup: &str) -> Patch {
        let s = self.source();
        // A paragraph may hold the line end that closes it.
        let end = s[..end].trim_end_matches(['\n', '\r', ' ', '\t']).len();
        let rest = &s[end..];
        let gap = rest.len() - rest.trim_start_matches(['\n', '\r', ' ', '\t']).len();
        let lead = if end == 0 { "" } else { "\n\n" };
        let trail = if gap == rest.len() {
            // Last in the file, which keeps its final line end.
            ""
        } else if rest[..gap].matches('\n').count() >= 2 {
            ""
        } else {
            "\n\n"
        };
        // A single line end after the block gives way to blank lines.
        let replaced = if trail.is_empty() { 0 } else { gap };
        Patch {
            range: end..end + replaced,
            text: format!("{lead}{markup}{trail}"),
        }
    }

    pub(crate) fn spot(&self, at: usize) -> Result<Spot, EditError> {
        let s = self.source();
        if at > s.len() || !s.is_char_boundary(at) {
            return Err(EditError::OutOfBounds);
        }
        let own = |b: &&crate::Block| b.range.start <= at && at <= b.range.end;
        let touching: Vec<&crate::Block> = self.blocks.iter().filter(own).collect();
        // Text beside the spot counts before the space between blocks.
        let Some(block) = touching
            .iter()
            .find(|b| !matches!(b.kind, BlockKind::Break | BlockKind::Comment))
            .or(touching.first())
        else {
            return Ok(Spot::After(s.len()));
        };
        match block.kind {
            BlockKind::Break => {
                if s[block.range.start..at].matches('\n').count() >= 2 {
                    Ok(Spot::Blank(block.range.clone()))
                } else {
                    Ok(Spot::After(block.range.start))
                }
            }
            BlockKind::Paragraph => {
                // Only plain text at the top of the paragraph can split.
                let mut offset = 0;
                for node in self.src.root().children() {
                    let end = offset + node.len();
                    if offset < at && at < end && !splits(node.kind()) {
                        return Ok(Spot::After(block.range.end));
                    }
                    // Between a `#` and its expression.
                    if end == at && node.kind() == SyntaxKind::Hash {
                        return Ok(Spot::After(block.range.end));
                    }
                    offset = end;
                }
                Ok(Spot::Split(block.range.clone()))
            }
            _ => {
                // After the whole list, not in the middle of its items.
                let mut end = block.range.end;
                if crate::is_item(&block.kind) {
                    let from = self
                        .blocks
                        .iter()
                        .position(|b| b.range == block.range)
                        .unwrap_or(0);
                    for b in &self.blocks[from..] {
                        match &b.kind {
                            k if crate::is_item(k) => end = b.range.end,
                            BlockKind::Break if s[b.range.clone()].matches('\n').count() < 2 => {}
                            _ => break,
                        }
                    }
                }
                Ok(Spot::After(end))
            }
        }
    }
}

fn splits(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Text | SyntaxKind::Space | SyntaxKind::SmartQuote
    )
}

/// Whether `node` is a call to one of the live data functions.
fn data_call(node: &SyntaxNode) -> bool {
    node.cast::<ast::FuncCall>()
        .is_some_and(|c| match c.callee() {
            Expr::Ident(i) => {
                i.get() == EACH_FUNCTION || DATA_FUNCTIONS.contains(&i.get().as_str())
            }
            _ => false,
        })
}

fn find_call<'a>(node: &LinkedNode<'a>, range: &Range<usize>) -> Option<LinkedNode<'a>> {
    if node.kind() == SyntaxKind::FuncCall && node.range() == *range {
        return Some(node.clone());
    }
    node.children()
        .filter(|c| c.range().start <= range.start && range.end <= c.range().end)
        .find_map(|c| find_call(&c, range))
}
