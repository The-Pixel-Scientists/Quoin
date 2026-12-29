//! The lines of a table and the shades of its rows and cells (issue #416),
//! and how much room its rows have (issue #487).
//! Each choice is written as one short setting that anyone who knows Typst
//! would write, and is known again by those same words.

use std::ops::Range;

use serde::Deserialize;

use super::{CellBlock, Document, Draft, EditError, Patch, Shape, arguments, inside, named};

/// Has the words of a cell be white where the colour behind it is a dark one,
/// as they are in Word (issue #549). Words with a colour of their own keep it,
/// and headings go without the one that they have in the document.
pub const LIGHT_WORDS: &str = "#show table.cell: it => if type(it.fill) == color and luma(it.fill).components().first() < 46% { set text(fill: white); show heading: set text(fill: white); it } else { it }\n";

/// Whether white words are easier to read on a colour than black ones.
pub fn is_dark(colour: [u8; 3]) -> bool {
    let [r, g, b] = colour.map(|part| (f64::from(part) / 255.0).powf(2.2));
    0.2126 * r + 0.7152 * g + 0.0722 * b < 0.179
}

/// Which lines a table has.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lines {
    /// Whatever the document or its template says.
    #[default]
    Document,
    All,
    /// Over, between and under the rows, and none down the table.
    Across,
    /// One, under the first row.
    Top,
    /// Those of [`crate::signing_markup`]: one under each place to write in.
    Signing,
    None,
}

/// Which rows of a table are shaded.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shades {
    #[default]
    Document,
    /// The first row.
    Top,
    /// Every other row.
    Rows,
    Both,
}

/// How much room is over and under the words of a table. A row still grows
/// with them, which one of a set height would not.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Room {
    #[default]
    Document,
    More,
    /// Enough to write in by hand.
    Write,
}

impl Room {
    const WRITTEN: [Self; 2] = [Self::More, Self::Write];

    /// The value of `inset:`.
    pub fn typst(self) -> Option<&'static str> {
        match self {
            Self::Document => None,
            Self::More => Some("(y: 9pt)"),
            Self::Write => Some("(y: 14pt)"),
        }
    }

    /// The nearest to that of a table with rows of these `heights`, in
    /// points, where they say.
    pub fn of(heights: &[Option<f64>]) -> Self {
        let mut heights: Vec<f64> = heights.iter().map(|h| h.unwrap_or(0.0)).collect();
        heights.sort_by(f64::total_cmp);
        match heights.get(heights.len() / 2) {
            Some(30.0..) => Self::Write,
            Some(20.0..) => Self::More,
            _ => Self::Document,
        }
    }
}

impl Lines {
    const WRITTEN: [Self; 5] = [
        Self::All,
        Self::Across,
        Self::Top,
        Self::Signing,
        Self::None,
    ];

    /// The value of `stroke:`.
    pub fn typst(self) -> Option<&'static str> {
        match self {
            Self::Document => None,
            Self::All => Some("0.5pt"),
            Self::Across => Some("(x: none, y: 0.5pt)"),
            Self::Top => Some("(_, y) => if y == 0 { (bottom: 0.5pt) }"),
            Self::Signing => Some("(x, _) => if calc.odd(x) { (bottom: 0.5pt) }"),
            Self::None => Some("none"),
        }
    }
}

impl Shades {
    const WRITTEN: [Self; 3] = [Self::Top, Self::Rows, Self::Both];

    /// The grey behind row `row`, counted from the first.
    pub fn behind(self, row: usize) -> Option<u8> {
        let top = matches!(self, Self::Top | Self::Both);
        let rows = matches!(self, Self::Rows | Self::Both);
        match row {
            0 => top.then_some(225),
            row => (rows && row % 2 == 0).then_some(242),
        }
    }

    /// The value of `fill:`.
    pub fn typst(self) -> Option<&'static str> {
        match self {
            Self::Document => None,
            Self::Top => Some("(_, y) => if y == 0 { luma(225) }"),
            Self::Rows => Some("(_, y) => if y > 0 and calc.even(y) { luma(242) }"),
            Self::Both => {
                Some("(_, y) => if y == 0 { luma(225) } else if calc.even(y) { luma(242) }")
            }
        }
    }
}

/// Where a setting is, whole, and its value.
type Setting = (Range<usize>, Range<usize>);

/// Whether `value` is one of those above, which the editor can show and
/// change, though it holds code.
pub(crate) fn is_known(value: &str) -> bool {
    let lines = Lines::WRITTEN.iter().filter_map(|l| l.typst());
    let shades = Shades::WRITTEN.iter().filter_map(|s| s.typst());
    lines
        .chain(shades)
        .chain(Room::WRITTEN.iter().filter_map(|r| r.typst()))
        .any(|known| known == value)
        || is_of_cell(value)
}

/// Whether `value` is the lines of one cell, by its sides, as an imported
/// table has them: `(top: 0.5pt, bottom: 0.5pt)`.
fn is_of_cell(value: &str) -> bool {
    let inner = value.strip_prefix('(').and_then(|v| v.strip_suffix(')'));
    inner.is_some_and(|sides| {
        sides.split(", ").all(|side| {
            let (side, line) = side.split_once(": ").unwrap_or_default();
            matches!(side, "top" | "right" | "bottom" | "left") && line == "0.5pt"
        })
    })
}

impl Document {
    /// Patch to give the table at `call` other lines, other shades or other
    /// room. What is `None` stays as it is.
    pub fn set_table_look(
        &self,
        call: Range<usize>,
        lines: Option<Lines>,
        shades: Option<Shades>,
        room: Option<Room>,
    ) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        let mut added = Vec::new();
        let mut edits = Vec::new();
        let changes = [
            ("stroke", lines.map(Lines::typst)),
            ("fill", shades.map(Shades::typst)),
            ("inset", room.map(Room::typst)),
        ];
        for (name, value) in changes {
            let Some(value) = value else { continue };
            let now = self.setting_of(&call, name)?;
            match (now, value) {
                (Some((_, range)), Some(value)) => edits.push((range, value.to_string())),
                (Some((whole, _)), None) => {
                    edits.push((self.with_comma(&whole), String::new()));
                }
                (None, Some(value)) => added.push(format!("{name}: {value}")),
                (None, None) => {}
            }
        }
        if !added.is_empty() {
            edits.push(self.after_columns(&shape, &added));
        }
        // Those of single cells would show through the new ones.
        let cells = shape.parts().into_iter().flatten().flat_map(|p| &p.cells);
        for cell in cells.filter(|_| lines.is_some()) {
            let mut plain = cell.clone();
            plain
                .settings
                .retain(|(name, value)| name != "stroke" || !is_of_cell(value));
            if plain.settings.len() < cell.settings.len() {
                let text = plain.written(&shape.name, plain.columns, plain.rows, &plain.body);
                edits.push((cell.range.clone(), text));
            }
        }
        if edits.is_empty() {
            return Err(EditError::NoNeighbour);
        }
        Ok(self.without_ends(self.combine(edits)))
    }

    /// The setting `name` of the table at `call`.
    fn setting_of(&self, call: &Range<usize>, name: &str) -> Result<Option<Setting>, EditError> {
        let (start, node, _) = self.table_node(call)?;
        let all = arguments(node, start).into_iter();
        let mut own = all.filter_map(|(whole, a)| {
            let (key, value, _) = named(a, whole.start)?;
            (key == name).then_some((whole, value))
        });
        Ok(own.next())
    }

    /// The edit that adds `settings` to a table, after its columns.
    pub(super) fn after_columns(
        &self,
        shape: &Shape,
        settings: &[String],
    ) -> (Range<usize>, String) {
        let s = self.source();
        let Some((count, _)) = &shape.count else {
            let at = shape.close_paren;
            return (at..at, self.after_last_arg(at, &settings.join(", ")));
        };
        let line = s[..count.start].rfind('\n').map_or(0, |i| i + 1);
        let before = &s[line..count.start];
        let indent = &before[..before.len() - before.trim_start().len()];
        let alone = line > 0 && before.trim_start().starts_with("columns");
        let gap = if alone {
            format!(",\n{indent}")
        } else {
            ", ".into()
        };
        let text = settings.iter().map(|s| format!("{gap}{s}")).collect();
        (count.end..count.end, text)
    }

    /// Patch to put `colour` behind the cells in `block` of the table at
    /// `call`, or to take off the one they have.
    pub fn fill_behind(
        &self,
        call: Range<usize>,
        block: CellBlock,
        colour: Option<[u8; 3]>,
    ) -> Result<Patch, EditError> {
        if let Some(inside) = self.cells_inside(&call)? {
            let patch = inside.fill_behind(call.start..call.start + 1, block, colour)?;
            return Ok(self.as_patch_here(&inside, (patch, 0))?.0);
        }
        let shape = self.table_shape(&call)?;
        let cells = shape.cells_of(&block)?;
        let &(n, first, _) = cells.first().ok_or(EditError::OutOfBounds)?;
        let one = shape.cell(n, first).ok_or(EditError::OutOfBounds)?;
        let mut draft = Draft::of(&shape, (n, one.row, one.column));
        for &(n, i, _) in &cells {
            let mut cell = shape.cell(n, i).ok_or(EditError::OutOfBounds)?.clone();
            // Code that gives a cell may give one with settings of its own.
            inside(&cell)?;
            cell.settings.retain(|(name, _)| name != "fill");
            if let Some([r, g, b]) = colour {
                let value = format!("rgb(\"#{r:02x}{g:02x}{b:02x}\")");
                cell.settings.push(("fill".into(), value));
            }
            draft.part(n)[i].text =
                Some(cell.written(&shape.name, cell.columns, cell.rows, &cell.body));
        }
        Ok(self.write_table(&shape, &draft)?.0)
    }
}
