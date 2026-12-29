// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures side by side (issue #370): a `grid` whose every part is one
//! picture or chart, with the caption, number and name it has on its own.
//!
//! Each stands in content of its own, `[#figure(...) <name>]`, as a name
//! can only follow a call there.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;

use serde::Deserialize;
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::pictures::{arguments, find};
use crate::wide::{apart, without};
use crate::{BlockKind, Document, EditError, Patch, PictureLook, callee_name, picture_markup};

/// The most pictures there can be next to each other.
pub const MOST_BESIDE: usize = 4;

const GAP: &str = "1em";

/// What to do with one picture of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowChange {
    /// Changes places with the one before it.
    Left,
    /// Changes places with the one after it.
    Right,
    /// Stands on its own, over the row if it was the first and under it if not.
    Out,
    /// Goes, with its caption.
    Remove,
}

/// Pictures next to each other, or one alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// Each picture's call with its `#` and its name.
    pub parts: Vec<String>,
    /// How wide each column is, as written. Nothing for one alone.
    pub columns: Option<String>,
    /// What else the grid is told, such as `gutter: 1em`.
    pub settings: Vec<String>,
    /// The name of the grid itself.
    pub name: String,
}

impl Row {
    /// The picture `nth` and the next one change places, each with its width.
    fn change_places(&mut self, nth: usize) {
        self.parts.swap(nth, nth + 1);
        if let Some(mut widths) = self.columns.as_deref().and_then(widths_in)
            && nth + 1 < widths.len()
        {
            widths.swap(nth, nth + 1);
            self.columns = Some(format!("({})", widths.join(", ")));
        }
    }

    /// The row in Typst, or the picture where it is the only one, and where
    /// each picture starts in it.
    pub fn written(self) -> (String, Vec<usize>) {
        if let [only] = &self.parts[..] {
            return (only.clone(), vec![0]);
        }
        let mut starts = Vec::new();
        let each = vec!["1fr"; self.parts.len()].join(", ");
        let columns = self.columns.unwrap_or_else(|| format!("({each})"));
        let mut out = format!("#grid(\n  columns: {columns},\n");
        for setting in &self.settings {
            let _ = writeln!(out, "  {setting},");
        }
        for part in &self.parts {
            starts.push(out.len() + 3);
            let _ = writeln!(out, "  [{}],", moved_in(part));
        }
        out.push(')');
        out.push_str(&self.name);
        (out, starts)
    }
}

/// The most pictures that go in at once.
pub const MOST_PICTURES: usize = 60;

/// One of several pictures that go in at once.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewPicture {
    pub path: String,
    #[serde(default)]
    pub alt: String,
}

/// `pictures` in rows of `across` (issue #514). Each is as wide as its shape
/// has it, so that all in a row are as high as each other.
fn pictures_in_rows(
    pictures: &[NewPicture],
    across: usize,
    shapes: &HashMap<String, f64>,
) -> Option<String> {
    if !(1..=MOST_PICTURES).contains(&pictures.len()) || !(1..=MOST_BESIDE).contains(&across) {
        return None;
    }
    let one = |p: &NewPicture| picture_markup(&p.path, &p.alt, "");
    if across == 1 {
        let all: Vec<_> = pictures.iter().map(one).collect();
        return Some(all.join("\n\n"));
    }
    // One is as wide as the others where the shape of any is not known.
    let known = pictures
        .iter()
        .map(|p| shape_in(shapes, &format!("/{}", p.path)));
    let known: Option<Vec<f64>> = known.collect();
    let known = known.unwrap_or_else(|| vec![1.0; pictures.len()]);
    let mut over = None;
    let rows = pictures.chunks(across).zip(known.chunks(across));
    let rows = rows.map(|(row, shapes)| {
        let mut widths = shapes.to_vec();
        let sum: f64 = widths.iter().sum();
        // A last row that is not full leaves room at its end, for pictures
        // that are as high as those over them.
        let missing = across - row.len();
        if missing > 0 {
            let usual = sum / row.len() as f64;
            let over = over.map_or(usual * missing as f64, |over: f64| over - sum);
            widths.extend(vec![(over / missing as f64).max(usual / 4.0); missing]);
        }
        over = Some(sum);
        let columns = columns_of(&widths);
        let mut out = format!("#grid(\n  columns: {columns},\n  gutter: {GAP},\n");
        for part in row {
            let _ = writeln!(out, "  [{}],", moved_in(&one(part)));
        }
        out + ")"
    });
    Some(rows.collect::<Vec<_>>().join("\n\n"))
}

/// The shape of the picture at `path`, as written, where that is known and it
/// can share a row: a thin line would have next to no width, or leave none.
fn shape_in(shapes: &HashMap<String, f64>, path: &str) -> Option<f64> {
    let shape = shapes.get(path).copied();
    shape.filter(|shape| (0.2..=5.0).contains(shape))
}

/// `columns:` for those `widths`, against each other.
fn columns_of(widths: &[f64]) -> String {
    let most = widths.iter().copied().fold(0.0, f64::max);
    let least = widths.iter().copied().fold(f64::MAX, f64::min);
    let all = widths.iter().map(|w| match most / least < 1.02 {
        true => "1fr".to_owned(),
        false => format!("{}fr", (w * 100.0).round() / 100.0),
    });
    format!("({})", all.collect::<Vec<_>>().join(", "))
}

/// The widths in `columns: (...)`, as written, where that can be told.
fn widths_in(value: &str) -> Option<Vec<&str>> {
    let widths = value.trim().strip_prefix('(')?.strip_suffix(')')?;
    if widths.contains(['(', '[']) || widths.contains("..") {
        return None;
    }
    let all = widths.split(',').map(str::trim);
    Some(all.filter(|w| !w.is_empty()).collect())
}

/// How many columns `columns: ...` makes, where that can be told.
fn columns_in(value: &str) -> Option<usize> {
    let value = value.trim();
    if let Ok(count) = value.parse() {
        return Some(count);
    }
    widths_in(value).map(|w| w.len())
}

/// Whether a line end in `text` may have spaces put after it. In code or in
/// a string they would be more of it.
fn lines_are_free(text: &str) -> bool {
    fn held(node: &LinkedNode, text: &str) -> bool {
        let whole = matches!(
            node.kind(),
            SyntaxKind::Raw | SyntaxKind::Str | SyntaxKind::BlockComment
        );
        if whole {
            return text[node.range()].contains('\n');
        }
        node.children().any(|c| held(&c, text))
    }
    let root = typst_syntax::parse(text);
    !held(&LinkedNode::new(&root), text)
}

/// Where the caption of the figure that starts at `start` in `text` ends.
pub(crate) fn caption_end(text: &str, start: usize) -> Option<usize> {
    let root = typst_syntax::parse(&text[start..]);
    let root = LinkedNode::new(&root);
    let figure = root
        .children()
        .find(|n| n.kind() == SyntaxKind::FuncCall && n.range().start == 1)?;
    let args = arguments(&figure);
    let (_, caption) = args.iter().find(|(n, _)| n.as_deref() == Some("caption"))?;
    let words = caption.children().next_back()?;
    (words.kind() == SyntaxKind::ContentBlock).then(|| start + words.range().end - 1)
}

/// `part` as it stands in the row, its lines two spaces further in.
pub(crate) fn moved_in(part: &str) -> String {
    if lines_are_free(part) {
        part.replace('\n', "\n  ")
    } else {
        part.to_string()
    }
}

/// `part` as it stands on its own again.
pub(crate) fn moved_out(part: &str) -> String {
    let inner = part.lines().skip(1);
    if inner.clone().all(|l| l.is_empty() || l.starts_with("  ")) && lines_are_free(part) {
        part.replace("\n  ", "\n")
    } else {
        part.to_string()
    }
}

/// Whether `node` is a call that shows one picture or chart, in a figure or
/// at a side or as it is.
fn shows(node: &LinkedNode) -> bool {
    if node.kind() != SyntaxKind::FuncCall {
        return false;
    }
    let Some(name) = node.children().next().and_then(|c| callee_name(c.get())) else {
        return false;
    };
    let given = || {
        let all = arguments(node).into_iter();
        all.filter(|(name, _)| name.is_none()).map(|(_, arg)| arg)
    };
    match name.as_str() {
        "image" | "data-chart" => true,
        "figure" => given().next().is_some_and(|body| shows(&body)),
        "align" => given().nth(1).is_some_and(|body| shows(&body)),
        _ => false,
    }
}

/// The one picture call among `nodes`, where there is nothing else but its
/// name, and where the two start and end.
fn only_picture(nodes: &[LinkedNode]) -> Option<Range<usize>> {
    let mut kept = nodes
        .iter()
        .filter(|n| !matches!(n.kind(), SyntaxKind::Space | SyntaxKind::Parbreak));
    let hash = kept.next().filter(|n| n.kind() == SyntaxKind::Hash)?;
    let call = kept.next().filter(|n| shows(n))?;
    let end = match kept.next() {
        None => call.range().end,
        Some(name) if name.kind() == SyntaxKind::Label => name.range().end,
        Some(_) => return None,
    };
    kept.next().is_none().then(|| hash.range().start..end)
}

impl Document {
    /// Patch to put `pictures` in at `at` in rows of `across`, and where the
    /// writing goes on under the last of them.
    pub fn insert_pictures(
        &self,
        at: usize,
        pictures: &[NewPicture],
        across: usize,
    ) -> Result<(Patch, usize), EditError> {
        let markup =
            pictures_in_rows(pictures, across, &self.config.shapes).ok_or(EditError::WrongKind)?;
        let patch = self.insert_block(at, &markup)?;
        let end = patch.range.start + patch.text.trim_end().len();
        self.go_on_under(patch, end)
    }

    /// The pictures of the row whose `grid(...)` is `grid`, or nothing where
    /// it holds anything else.
    pub(crate) fn row_of(&self, grid: &LinkedNode) -> Option<Row> {
        let s = self.source();
        if grid.children().next().and_then(|c| callee_name(c.get()))? != "grid" {
            return None;
        }
        let mut row = Row {
            parts: Vec::new(),
            columns: None,
            settings: Vec::new(),
            name: String::new(),
        };
        for (name, arg) in arguments(grid) {
            match name.as_deref() {
                Some("columns") => {
                    let value = arg.children().next_back()?;
                    row.columns = Some(s[value.range()].to_string());
                }
                Some(_) => row.settings.push(s[arg.range()].to_string()),
                None if arg.kind() == SyntaxKind::ContentBlock => {
                    let body = arg.children().find(|c| c.kind() == SyntaxKind::Markup)?;
                    let nodes: Vec<LinkedNode> = body.children().collect();
                    row.parts.push(moved_out(&s[only_picture(&nodes)?]));
                }
                None if shows(&arg) => row.parts.push(format!("#{}", moved_out(&s[arg.range()]))),
                None => return None,
            }
        }
        (!row.parts.is_empty()).then_some(row)
    }

    /// The pictures that are all of block `block`: a row, or one.
    pub(crate) fn pictures_of(&self, block: usize) -> Option<Row> {
        let b = self.blocks().get(block)?;
        if b.kind != BlockKind::Paragraph {
            return None;
        }
        let whole = b.range.start..b.range.start + self.source()[b.range.clone()].trim_end().len();
        let nodes: Vec<LinkedNode> = self
            .tops()
            .filter(|n| n.range().start >= whole.start && n.range().end <= whole.end)
            .collect();
        if let Some(range) = only_picture(&nodes) {
            return Some(Row {
                parts: vec![self.source()[range].to_string()],
                columns: None,
                settings: vec![format!("gutter: {GAP}")],
                name: String::new(),
            });
        }
        let [hash, grid, rest @ ..] = &nodes[..] else {
            return None;
        };
        if hash.kind() != SyntaxKind::Hash || grid.kind() != SyntaxKind::FuncCall {
            return None;
        }
        let row = self.row_of(grid)?;
        let name = rest.iter().filter(|n| n.kind() != SyntaxKind::Space);
        name.clone()
            .all(|n| n.kind() == SyntaxKind::Label)
            .then(|| Row {
                name: name
                    .map(|n| format!(" {}", &self.source()[n.range()]))
                    .collect(),
                ..row
            })
    }

    /// `part` as it can stand in a row: as wide as there is room for, and
    /// not at the top or foot of a page.
    fn for_a_row(&self, part: &str) -> Result<String, EditError> {
        let mut doc = Document::open(part, self.config.clone());
        let take = |doc: &Document, patch: Patch| {
            let mut text = doc.source().to_string();
            text.replace_range(patch.range, &patch.text);
            Document::open(text, self.config.clone())
        };
        if let Some(picture) = doc.picture_uses().first().map(|p| p.range.clone()) {
            let patch = doc.set_across(picture, false)?;
            doc = take(&doc, patch);
        }
        if let Some(picture) = doc.picture_uses().first().map(|p| p.range.clone()) {
            let look = PictureLook {
                width: Some(String::new()),
                ..PictureLook::default()
            };
            let patch = doc.set_picture(picture, &look)?;
            // Only where it has a width: the call is written anew.
            let old = &doc.source()[patch.range.clone()];
            if old.contains("width") || old.contains("height") {
                doc = take(&doc, patch);
            }
        }
        let mut text = doc.source().to_string();
        let root = LinkedNode::new(doc.syntax());
        let figure = root
            .children()
            .find(|n| n.kind() == SyntaxKind::FuncCall)
            .filter(|n| {
                n.children()
                    .next()
                    .is_some_and(|c| c.leaf_text() == "figure")
            });
        let args = figure.map(|f| arguments(&f)).unwrap_or_default();
        let mut gone: Vec<Range<usize>> = Vec::new();
        for (i, (name, arg)) in args.iter().enumerate() {
            if matches!(name.as_deref(), Some("placement" | "scope")) {
                gone.extend(without(arg, i + 1 == args.len()));
            }
        }
        for range in apart(gone).into_iter().rev() {
            text.replace_range(range, "");
        }
        Ok(text)
    }

    /// Patch that puts the picture or row in `block` beside the picture or
    /// row right above it, and where its caption ends after that. Apply it
    /// with [`Document::apply_locked`].
    pub fn put_beside(&self, block: usize) -> Result<(Patch, Option<usize>), EditError> {
        let under = self.pictures_of(block).ok_or(EditError::WrongKind)?;
        let above = (0..block)
            .rev()
            .find(|i| self.blocks()[*i].kind != BlockKind::Break)
            .ok_or(EditError::NoNeighbour)?;
        let over = self.pictures_of(above).ok_or(EditError::NoNeighbour)?;
        if over.parts.len() + under.parts.len() > MOST_BESIDE {
            return Err(EditError::OutOfBounds);
        }
        let s = self.source();
        let start = self.blocks()[above].range.start;
        let end = &self.blocks()[block].range;
        let end = end.start + s[end.clone()].trim_end().len();
        if self.has_comment(&(start..end)) {
            return Err(EditError::Locked);
        }
        // The row there is keeps what it is told, the upper one of two first.
        let (settings, name) = match over.parts.len() {
            1 => (under.settings.clone(), under.name.clone()),
            _ => (over.settings.clone(), over.name.clone()),
        };
        let nth = over.parts.len();
        // Those in a row already have no width to lose.
        let mut parts = Vec::new();
        for row in [over, under] {
            let alone = row.parts.len() == 1;
            for part in row.parts {
                parts.push(if alone { self.for_a_row(&part)? } else { part });
            }
        }
        let shapes = parts.iter().map(|p| self.shape_of(p));
        let shapes: Option<Vec<f64>> = shapes.collect();
        let row = Row {
            columns: shapes.map(|s| columns_of(&s)),
            parts,
            settings,
            name,
        };
        let (text, starts) = row.written();
        let caret = caption_end(&text, starts[nth]).map(|at| start + at);
        let range = start..end;
        Ok((Patch { range, text }, caret))
    }

    /// Says what shapes the pictures have, which their files decide.
    pub fn knows_shapes(&mut self, shapes: HashMap<String, f64>) {
        self.config.shapes = shapes;
    }

    /// The shape of the picture that `part` of a row shows, where it is known.
    fn shape_of(&self, part: &str) -> Option<f64> {
        let part = Document::open(part, self.config.clone());
        shape_in(&self.config.shapes, &part.picture_uses().first()?.path)
    }

    /// `patch`, which puts another file in the place of a picture, and the
    /// pictures of its row as high as each other after it if they were before.
    pub(crate) fn kept_level(&self, patch: Patch) -> Patch {
        let mut made = self.source().to_string();
        made.replace_range(patch.range.clone(), &patch.text);
        let after = Document::open(made, self.config.clone());
        let level = || {
            let within = |d: &Document| {
                let on = |b: &crate::Block| b.range.contains(&patch.range.start);
                d.pictures_of(d.blocks().iter().position(on)?)
            };
            let (old, new) = (within(self)?, within(&after)?);
            let columns = old.columns?;
            let widths = widths_in(&columns)?.into_iter();
            let widths = widths.map(|w| w.strip_suffix("fr")?.trim().parse().ok());
            let mut widths: Vec<f64> = widths.collect::<Option<_>>()?;
            let count = new.parts.len();
            if widths.len() < count {
                return None;
            }
            // What a picture is as wide as for each of its shape.
            let mut scale = None;
            for (part, width) in old.parts.iter().zip(&widths) {
                let one = width / self.shape_of(part)?;
                let first: f64 = *scale.get_or_insert(one);
                if (one / first - 1.0).abs() > 0.03 {
                    return None;
                }
            }
            let all: f64 = widths.iter().sum();
            for (part, width) in new.parts.iter().zip(&mut widths) {
                *width = self.shape_of(part)? * scale?;
            }
            // Room at the end of a last row makes up for it.
            let taken: f64 = widths[..count].iter().sum();
            let empty = widths.len() - count;
            for width in &mut widths[count..] {
                *width = ((all - taken) / empty as f64).max(taken / count as f64 / 4.0);
            }
            let start = after.source()[..=patch.range.start].rfind("#grid(")?;
            let at = start + after.source()[start..].find(&columns)?;
            let mut text = after.source().to_string();
            text.replace_range(at..at + columns.len(), &columns_of(&widths));
            Some(Patch::between(self.source(), &text))
        };
        level().unwrap_or(patch)
    }

    /// Whether `range` has a comment in it, outside of what a picture says.
    pub(crate) fn has_comment(&self, range: &Range<usize>) -> bool {
        fn walk(node: &LinkedNode, range: &Range<usize>) -> bool {
            let at = node.range();
            if at.end <= range.start || at.start >= range.end {
                return false;
            }
            matches!(
                node.kind(),
                SyntaxKind::LineComment | SyntaxKind::BlockComment
            ) || node.children().any(|c| walk(&c, range))
        }
        walk(&LinkedNode::new(self.syntax()), range)
    }

    /// Patch that does `change` to the picture at `call` in the row it is
    /// in, and where its caption ends after that, or the caption of the one
    /// next to it where it has gone. Apply it with
    /// [`Document::apply_locked`].
    pub fn change_row(
        &self,
        call: Range<usize>,
        change: RowChange,
    ) -> Result<(Patch, Option<usize>), EditError> {
        self.owned_block_for(&call)?;
        let s = self.source();
        let on = |b: &crate::Block| b.range.start <= call.start && call.end <= b.range.end;
        let block = self
            .blocks()
            .iter()
            .position(on)
            .ok_or(EditError::OutOfBounds)?;
        let mut row = self
            .pictures_of(block)
            .filter(|r| r.parts.len() > 1 || r.columns.is_some())
            .ok_or(EditError::WrongKind)?;
        let whole = self.blocks()[block].range.clone();
        let whole = whole.start..whole.start + s[whole].trim_end().len();
        if self.has_comment(&whole) {
            return Err(EditError::Locked);
        }
        let root = LinkedNode::new(self.syntax());
        let mut held = find(&root, &call, &["image", "data-chart"]).ok_or(EditError::WrongKind)?;
        // Up to the part of the grid that it is in.
        let grid = loop {
            let up = held.parent().ok_or(EditError::WrongKind)?.clone();
            if up.kind() == SyntaxKind::Args && up.parent().is_some_and(|g| self.is_row(g)) {
                break up.parent().ok_or(EditError::WrongKind)?.clone();
            }
            held = up;
        };
        let mut nth = arguments(&grid)
            .iter()
            .filter(|(name, _)| name.is_none())
            .position(|(_, arg)| arg.range() == held.range())
            .ok_or(EditError::WrongKind)?;
        let last = row.parts.len() - 1;
        let mut alone = None;
        match change {
            RowChange::Left if nth > 0 => row.change_places(nth - 1),
            RowChange::Right if nth < last => row.change_places(nth),
            RowChange::Left | RowChange::Right => return Err(EditError::NoNeighbour),
            RowChange::Out | RowChange::Remove => {
                // One more row than it has pictures for keeps its columns.
                if row.columns.as_deref().and_then(columns_in) == Some(row.parts.len()) {
                    let columns = row.columns.take();
                    row.columns = columns.as_deref().and_then(widths_in).map(|mut widths| {
                        widths.remove(nth);
                        format!("({})", widths.join(", "))
                    });
                }
                let part = row.parts.remove(nth);
                alone = (change == RowChange::Out).then_some(part);
            }
        }
        let left = row.parts.len();
        if left == 0 && alone.is_none() {
            return self
                .remove_piece(block)
                .map(|(patch, caret)| (patch, Some(caret)));
        }
        match change {
            RowChange::Left => nth -= 1,
            RowChange::Right => nth += 1,
            RowChange::Remove => nth = nth.min(left - 1),
            RowChange::Out => {}
        }
        let (rest, starts) = match left {
            0 => (String::new(), Vec::new()),
            _ => row.written(),
        };
        let (text, at) = match alone {
            None => (rest, starts[nth]),
            Some(part) if rest.is_empty() => (part, 0),
            Some(part) if nth == 0 => (format!("{part}\n\n{rest}"), 0),
            Some(part) => (format!("{rest}\n\n{part}"), rest.len() + 2),
        };
        let caret = caption_end(&text, at).map(|at| whole.start + at);
        let patch = Patch { range: whole, text };
        Ok((patch, caret))
    }

    /// The figures of the row whose `grid(...)` is `grid`, each of which can
    /// have a name of its own.
    pub(crate) fn figures_beside<'a>(&self, grid: &LinkedNode<'a>) -> Vec<LinkedNode<'a>> {
        if !self.is_row(grid) {
            return Vec::new();
        }
        let figure = |n: &LinkedNode| {
            n.kind() == SyntaxKind::FuncCall
                && n.children()
                    .next()
                    .is_some_and(|c| c.leaf_text() == "figure")
        };
        arguments(grid)
            .into_iter()
            .filter(|(name, arg)| name.is_none() && arg.kind() == SyntaxKind::ContentBlock)
            .filter_map(|(_, arg)| arg.children().find(|c| c.kind() == SyntaxKind::Markup))
            .filter_map(|body| body.children().find(figure))
            .collect()
    }

    fn is_row(&self, call: &LinkedNode) -> bool {
        call.kind() == SyntaxKind::FuncCall && self.row_of(call).is_some()
    }
}
