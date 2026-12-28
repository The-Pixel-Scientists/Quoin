//! Edits to several cells of a table at once.

use quoin_source::{CellBlock, CellWords, CellsChange, Config, Document, Dressing, EditError};

const TABLE: &str = "#table(\n  columns: 3,\n  table.header[A][B][C],\n  [1], [2], [3],\n  [4], [*5* and more], [6],\n  [7], [8], [9],\n)\n";

fn block(rows: [usize; 2], columns: [usize; 2]) -> CellBlock {
    CellBlock { rows, columns }
}

/// The table once `change` is done to `cells`, and what is after the cursor.
fn change(
    source: &str,
    cells: CellBlock,
    change: CellsChange,
) -> Result<(String, Option<String>), EditError> {
    let mut doc = Document::open(source, Config::default());
    let start = source.find("#table").unwrap();
    let (patch, caret) = doc.change_cells(start..start + 1, cells, change)?;
    let back = doc.apply(&patch)?;
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let made = doc.source().to_string();
    let after = caret.map(|at| made[at..].chars().take(3).collect());
    doc.apply(&back)?;
    assert_eq!(doc.source(), source);
    Ok((made, after))
}

fn mark(source: &str, cells: CellBlock, look: Option<Dressing>) -> String {
    let mut doc = Document::open(source, Config::default());
    let start = source.find("#table").unwrap();
    let patch = doc.mark_cells(start..start + 1, cells, look).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    doc.source().to_string()
}

#[test]
fn cells_are_emptied_and_stay() {
    let (made, caret) = change(TABLE, block([1, 2], [1, 2]), CellsChange::Clear).unwrap();
    let want = TABLE
        .replace("[2], [3]", "[], []")
        .replace("[*5* and more], [6]", "[], []");
    assert_eq!((made, caret), (want, None));
    // One that is merged and has settings keeps both.
    let merged = "#table(columns: 2, table.cell(colspan: 2, fill: red)[a], [b], [c])\n";
    let (made, _) = change(merged, block([0, 1], [0, 1]), CellsChange::Clear).unwrap();
    assert_eq!(
        made,
        "#table(columns: 2, table.cell(colspan: 2, fill: red)[], [], [])\n"
    );
    // Half of it is no block.
    let half = change(merged, block([0, 1], [0, 0]), CellsChange::Clear);
    assert_eq!(half, Err(EditError::Merged));
}

#[test]
fn a_block_becomes_one_cell_with_all_its_words() {
    let (made, caret) = change(TABLE, block([1, 2], [0, 1]), CellsChange::Merge).unwrap();
    assert!(
        made.contains("table.cell(colspan: 2, rowspan: 2)[1 2 4 *5* and more], [3]"),
        "{made}"
    );
    assert!(
        made.contains("[6]") && made.contains("[7], [8], [9]"),
        "{made}"
    );
    assert_eq!(caret.as_deref(), Some("], "));
    let up = change(TABLE, block([0, 1], [0, 0]), CellsChange::Merge);
    assert_eq!(up, Err(EditError::AcrossHeader));
    let one = change(TABLE, block([1, 1], [0, 0]), CellsChange::Merge);
    assert_eq!(one, Err(EditError::NoNeighbour));
    let header = change(TABLE, block([0, 0], [1, 2]), CellsChange::Merge).unwrap();
    assert!(header.0.contains("colspan: 2)[B C]"), "{}", header.0);
}

#[test]
fn rows_and_columns_go_together() {
    let (made, _) = change(TABLE, block([1, 2], [0, 0]), CellsChange::DeleteRows).unwrap();
    assert_eq!(
        made,
        TABLE.replace("  [1], [2], [3],\n  [4], [*5* and more], [6],\n", "")
    );
    let (made, _) = change(TABLE, block([1, 1], [1, 2]), CellsChange::DeleteColumns).unwrap();
    assert_eq!(
        made,
        "#table(\n  columns: 1,\n  table.header[A],\n  [1],\n  [4],\n  [7],\n)\n"
    );
    assert!(change(TABLE, block([0, 3], [0, 0]), CellsChange::DeleteRows).is_err());
    // As many come as are there, and the cursor goes in the first.
    let two = |rows, columns, what| change(TABLE, block(rows, columns), what).unwrap().0;
    assert_eq!(
        two([1, 2], [0, 0], CellsChange::RowsBelow),
        TABLE.replace("[6],\n", "[6],\n  [], [], [],\n  [], [], [],\n")
    );
    assert_eq!(
        two([2, 3], [1, 1], CellsChange::RowsAbove),
        TABLE.replace("[3],\n", "[3],\n  [], [], [],\n  [], [], [],\n")
    );
    let wider = |row: &str, at: usize| {
        let mut cells: Vec<_> = row.split(", ").collect();
        cells.splice(at..at, ["[]", "[]"]);
        cells.join(", ")
    };
    for (what, at) in [
        (CellsChange::ColumnsBefore, 1),
        (CellsChange::ColumnsAfter, 3),
    ] {
        let made = two([1, 1], [1, 2], what);
        assert!(made.contains("columns: 5"), "{made}");
        assert!(made.contains(&wider("[7], [8], [9]", at)), "{made}");
    }
    let (made, _) = change(TABLE, block([1, 1], [1, 2]), CellsChange::AlignRight).unwrap();
    assert!(made.contains("align: (auto, right, right)"), "{made}");
}

#[test]
fn the_words_in_a_block_are_marked_together() {
    let cells = block([1, 2], [0, 1]);
    let strong = mark(TABLE, cells, Some(Dressing::Strong));
    let want = TABLE
        .replace("[1], [2]", "[*1*], [*2*]")
        .replace("[4], [*5* and more]", "[*4*], [*5 and more*]");
    assert_eq!(strong, want);
    // Once all of them are, it takes them off.
    let plain = TABLE.replace("*5*", "5");
    assert_eq!(mark(&strong, cells, Some(Dressing::Strong)), plain);
    assert_eq!(mark(&strong, cells, None), plain);
    let red = mark(
        &plain,
        block([3, 3], [0, 2]),
        Some(Dressing::Colour(Some([255, 0, 0]))),
    );
    assert_eq!(
        red.matches("#text(fill: rgb(\"#ff0000\"))").count(),
        3,
        "{red}"
    );
    // In a figure, and one that is merged.
    let figure = "#figure(\n  table(columns: 2, [a], [b], table.cell(colspan: 2)[c], table.cell([d], fill: red), [e]),\n  caption: [Words],\n)\n";
    let mut doc = Document::open(figure, Config::default());
    let at = figure.find("table").unwrap();
    let all = block([0, 2], [0, 1]);
    let look = Some(Dressing::Strong);
    let patch = doc.mark_cells(at..at + 1, all, look).unwrap();
    doc.apply(&patch).unwrap();
    let strong = "table(columns: 2, [*a*], [*b*], table.cell(colspan: 2)[*c*], table.cell([*d*], fill: red), [*e*])";
    assert!(doc.source().contains(strong), "{}", doc.source());
    let patch = doc.mark_cells(at..at + 1, all, look).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), figure);
    // Cells that come after the brackets.
    let after = "#table(columns: 2)[a][b][c][d]\n";
    assert_eq!(
        mark(after, block([0, 1], [1, 1]), Some(Dressing::Emph)),
        "#table(columns: 2, [a], [_b_], [c], [_d_])\n"
    );
}

#[test]
fn cells_that_are_not_in_the_table_change_nothing() {
    for (rows, columns) in [([1, 1], [2, 3]), ([1, 1], [2, 1]), ([2, 1], [0, 0])] {
        let made = change(TABLE, block(rows, columns), CellsChange::Clear);
        assert_eq!(made, Err(EditError::OutOfBounds));
    }
}

#[test]
fn several_cells_are_written_at_once() {
    let words = |row, column, text: &str| CellWords {
        row,
        column,
        text: text.into(),
    };
    let write = |source: &str, all: &[CellWords]| {
        let mut doc = Document::open(source, Config::default());
        let start = source.find("table").unwrap();
        let patch = doc.write_cells(start..start + 1, all)?;
        doc.apply(&patch)?;
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        Ok::<_, EditError>(doc.source().to_string())
    };
    // What Typst reads as something else is written as words.
    let made = write(TABLE, &[words(1, 2, "£37.50"), words(3, 2, "#1_000")]).unwrap();
    let want = TABLE
        .replace("[3]", "[£37.50]")
        .replace("[9]", "[\\#1\\_000]");
    assert_eq!(made, want);
    // The settings of a cell stay, in a figure too.
    let figure =
        "#figure(table(columns: 2, [a], [b], table.cell(fill: red)[c], []), caption: [Words])\n";
    let made = write(figure, &[words(1, 0, "1"), words(1, 1, "2")]).unwrap();
    assert!(made.contains("table.cell(fill: red)[1], [2])"), "{made}");
    assert_eq!(
        write(TABLE, &[words(9, 0, "1")]),
        Err(EditError::OutOfBounds)
    );
}
