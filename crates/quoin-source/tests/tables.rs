//! What can be done to a table's rows, columns and cells.

use quoin_source::TableChange as C;
use quoin_source::{CellBlock, Config, Document, EditError, Lines, Room, Shades};

const TABLE: &str = "Intro.\n\n#table(\n  columns: 2,\n  table.header[Name][Age],\n  [Ann], [32],\n  [Bo], [41],\n)\n";

/// A year over two rows, and a total over two columns.
const MERGED: &str = "#table(\n  columns: (auto, 1fr, 1fr),\n  align: (left, right, right),\n  table.header(table.cell(colspan: 2)[When], [Boats]),\n  table.cell(rowspan: 2)[2024], [May], [12],\n  [June], [14],\n  table.cell(colspan: 2)[Total], [26],\n)\n";

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn call(doc: &Document) -> std::ops::Range<usize> {
    let s = doc.source();
    let start = s.find("#table").or_else(|| s.find("#grid")).unwrap();
    let end = s[start..].find("\n)").map(|at| start + at + 2);
    start..end.unwrap_or(s.trim_end().len())
}

/// The document after `change`, with `|` where the cursor goes.
#[track_caller]
fn after(src: &str, row: usize, column: usize, change: C) -> String {
    let mut doc = open(src);
    let (patch, caret) = doc.change_table(call(&doc), row, column, change).unwrap();
    let undo = doc
        .apply(&patch)
        .unwrap_or_else(|e| panic!("{e:?}: {patch:?}"));
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src, "undo restores the table");
    out
}

/// The cells after `change`, without what is before them.
#[track_caller]
fn cells(src: &str, row: usize, column: usize, change: C) -> String {
    let out = after(src, row, column, change);
    let (_, cells) = out.split_once("columns: ").unwrap();
    cells.to_string()
}

fn refused(src: &str, row: usize, column: usize, change: C) -> EditError {
    let doc = open(src);
    doc.change_table(call(&doc), row, column, change)
        .unwrap_err()
}

#[test]
fn rows_are_added_on_their_own_lines() {
    assert_eq!(
        after(TABLE, 1, 1, C::RowBelow),
        "Intro.\n\n#table(\n  columns: 2,\n  table.header[Name][Age],\n  [Ann], [32],\n  [], [|],\n  [Bo], [41],\n)\n"
    );
    // Under the header is the first of the other rows.
    for (row, change) in [(0, C::RowBelow), (1, C::RowAbove)] {
        let out = after(TABLE, row, 0, change);
        assert!(out.contains("[Age],\n  [|], [],\n  [Ann]"), "{out}");
    }
    let out = after(TABLE, 2, 0, C::RowBelow);
    assert!(out.contains("[Bo], [41],\n  [|], [],\n)"), "{out}");
    let out = after(TABLE, 0, 0, C::RowAbove);
    assert!(out.contains("table.header[|][][Name][Age],\n"), "{out}");
}

#[test]
fn rows_are_added_inline_when_written_inline() {
    let src = "#table(columns: 2, [a], [b], [c], [d])\n";
    assert_eq!(
        after(src, 0, 0, C::RowBelow),
        "#table(columns: 2, [a], [b], [|], [], [c], [d])\n"
    );
    let src = "#table(columns: 2, table.header[A][B])\n";
    assert_eq!(
        after(src, 0, 1, C::RowBelow),
        "#table(columns: 2, table.header[A][B], [], [|])\n"
    );
}

#[test]
fn rows_are_deleted() {
    let out = after(TABLE, 1, 1, C::DeleteRow);
    assert!(out.contains("[Age],\n  [Bo], [|41],\n)"), "{out}");
    let out = after(TABLE, 2, 0, C::DeleteRow);
    assert!(out.contains("[|Ann], [32],\n)"), "{out}");
    let out = after(TABLE, 0, 0, C::DeleteRow);
    assert!(out.contains("columns: 2,\n  [|Ann], [32],"), "{out}");
    assert_eq!(refused(TABLE, 3, 0, C::DeleteRow), EditError::OutOfBounds);
    let one = "#table(columns: 2, [a], [b])\n";
    assert_eq!(refused(one, 0, 0, C::DeleteRow), EditError::NoNeighbour);
    let under = "#table(\n  columns: 2,\n  table.header[A][B],\n  [a], [b],\n)\n";
    let out = after(under, 1, 1, C::DeleteRow);
    assert!(out.ends_with("table.header[A][|B],\n)\n"), "{out}");
}

#[test]
fn columns_come_and_go_with_their_heading() {
    assert_eq!(
        cells(TABLE, 1, 0, C::ColumnAfter),
        "3,\n  table.header[Name][][Age],\n  [Ann], [|], [32],\n  [Bo], [], [41],\n)\n"
    );
    assert_eq!(
        cells(TABLE, 0, 0, C::ColumnBefore),
        "3,\n  table.header[|][Name][Age],\n  [], [Ann], [32],\n  [], [Bo], [41],\n)\n"
    );
    assert_eq!(
        cells(TABLE, 1, 0, C::DeleteColumn),
        "1,\n  table.header[Age],\n  [|32],\n  [41],\n)\n"
    );
    assert_eq!(
        cells(TABLE, 1, 1, C::DeleteColumn),
        "1,\n  table.header[Name],\n  [|Ann],\n  [Bo],\n)\n"
    );
    let one = "#table(\n  columns: 1,\n  [a],\n)\n";
    assert_eq!(refused(one, 0, 0, C::DeleteColumn), EditError::NoNeighbour);
}

#[test]
fn settings_for_each_column_follow_the_columns() {
    let src =
        "#table(\n  columns: (1fr, auto),\n  align: (left, right),\n  fill: red,\n  [a], [b],\n)\n";
    let out = after(src, 0, 1, C::ColumnAfter);
    assert!(
        out.contains(
            "(1fr, auto, auto),\n  align: (left, right, right),\n  fill: red,\n  [a], [b], [|],"
        ),
        "{out}"
    );
    let out = after(src, 0, 1, C::DeleteColumn);
    assert!(
        out.contains("(1fr,),\n  align: (left,),\n  fill: red,\n  [|a],\n)"),
        "{out}"
    );
    let out = after(src, 0, 0, C::ColumnRight);
    assert!(
        out.contains("(auto, 1fr),\n  align: (right, left),\n  fill: red,\n  [b], [|a],"),
        "{out}"
    );
}

#[test]
fn merged_cells_reach_over_what_is_added() {
    // A row in the middle of the year.
    assert_eq!(
        cells(MERGED, 1, 1, C::RowBelow),
        "(auto, 1fr, 1fr),\n  align: (left, right, right),\n  table.header(table.cell(colspan: 2)[When], [Boats]),\n  table.cell(rowspan: 3)[2024], [May], [12],\n  [|], [],\n  [June], [14],\n  table.cell(colspan: 2)[Total], [26],\n)\n"
    );
    // Below the whole of it.
    let out = cells(MERGED, 1, 0, C::RowBelow);
    assert!(
        out.contains("[June], [14],\n  [|], [], [],\n  table.cell(colspan: 2)"),
        "{out}"
    );
    assert_eq!(
        cells(MERGED, 2, 1, C::ColumnBefore),
        "(auto, auto, 1fr, 1fr),\n  align: (left, right, right, right),\n  table.header(table.cell(colspan: 3)[When], [Boats]),\n  table.cell(rowspan: 2)[2024], [], [May], [12],\n  [|], [June], [14],\n  table.cell(colspan: 3)[Total], [26],\n)\n"
    );
    // The year goes on in the row that is left.
    let out = cells(MERGED, 1, 1, C::DeleteRow);
    assert!(
        out.contains("[Boats]),\n  [2024], [|June], [14],\n  table"),
        "{out}"
    );
    let out = cells(MERGED, 1, 0, C::DeleteColumn);
    assert!(
        out.contains(
            "table.header([When], [Boats]),\n  [|May], [12],\n  [June], [14],\n  [Total], [26],"
        ),
        "{out}"
    );
}

#[test]
fn a_row_is_copied_under_itself() {
    // #504.
    let out = after(TABLE, 1, 1, C::CopyRow);
    assert!(
        out.contains("  [Ann], [32],\n  [Ann], [|32],\n  [Bo], [41],\n)"),
        "{out}"
    );
    let last = after(TABLE, 2, 0, C::CopyRow);
    assert!(
        last.ends_with("  [Bo], [41],\n  [|Bo], [41],\n)\n"),
        "{last}"
    );
    // With what a cell has of its own, but not a name that others point at.
    let named = TABLE.replace("[Bo]", "table.cell(fill: red)[*Bo* #figure([x]) <bo>]");
    let named = after(&named, 2, 1, C::CopyRow);
    assert!(
        named.ends_with("<bo>], [41],\n  table.cell(fill: red)[*Bo* #figure([x]) ], [|41],\n)\n"),
        "{named}"
    );
    let total = after(MERGED, 3, 0, C::CopyRow);
    let row = "table.cell(colspan: 2)[Total], [26],\n";
    assert_eq!(total.replace('|', "").matches(row).count(), 2, "{total}");
    // The header is there once, and half of a cell over two rows is no row.
    assert_eq!(refused(TABLE, 0, 0, C::CopyRow), EditError::NoNeighbour);
    assert_eq!(refused(MERGED, 1, 1, C::CopyRow), EditError::Merged);
}

#[test]
fn rows_and_columns_change_places() {
    let out = after(TABLE, 2, 1, C::RowUp);
    assert!(out.contains("[Bo], [|41],\n  [Ann], [32],\n)"), "{out}");
    let out = after(TABLE, 1, 0, C::RowDown);
    assert!(out.contains("[Bo], [41],\n  [|Ann], [32],\n)"), "{out}");
    let out = after(TABLE, 0, 1, C::ColumnLeft);
    assert!(
        out.contains("table.header[|Age][Name],\n  [32], [Ann],\n  [41], [Bo],"),
        "{out}"
    );
    // Neither into the header nor off the end.
    assert_eq!(refused(TABLE, 1, 0, C::RowUp), EditError::NoNeighbour);
    assert_eq!(refused(TABLE, 2, 0, C::RowDown), EditError::NoNeighbour);
    assert_eq!(refused(TABLE, 1, 1, C::ColumnRight), EditError::NoNeighbour);
}

#[test]
fn what_is_merged_moves_as_one() {
    // The total goes above both months of the year.
    let up = after(MERGED, 3, 0, C::RowUp);
    assert!(
        up.contains(
            "[|Total], [26],\n  table.cell(rowspan: 2)[2024], [May], [12],\n  [June], [14],\n)"
        ),
        "{up}"
    );
    // And the year goes below it, from either of its rows.
    let down = after(MERGED, 1, 0, C::RowDown);
    assert_eq!(down.replace('|', ""), up.replace('|', ""));
    let down = after(MERGED, 2, 2, C::RowDown);
    assert!(down.contains("[June], [|14],\n)"), "{down}");
    // Its months change places inside it.
    let months = after(MERGED, 2, 1, C::RowUp);
    assert!(
        months.contains("table.cell(rowspan: 2)[2024], [|June], [14],\n  [May], [12],"),
        "{months}"
    );
    // The two columns under one heading go together past the third.
    let boats = after(MERGED, 1, 1, C::ColumnRight);
    assert!(boats.contains("columns: (1fr, auto, 1fr)"), "{boats}");
    assert!(boats.contains("align: (right, left, right)"), "{boats}");
    assert!(
        boats.contains("table.header([Boats], table.cell(colspan: 2)[When]),\n  [12], table.cell(rowspan: 2)[2024], [|May],\n  [14], [June],"),
        "{boats}"
    );
}

#[test]
fn lines_and_remarks_stay_where_they_are() {
    let src = "#table(\n  columns: 1,\n  [a],\n  [b],\n  table.hline(),\n  [c], // the total\n  [d],\n)\n";
    let out = after(src, 0, 0, C::RowDown);
    assert!(
        out.contains("[b],\n  [|a],\n  table.hline(),\n  [c], // the"),
        "{out}"
    );
    let out = after(src, 1, 0, C::RowBelow);
    assert!(
        out.contains("[b],\n  table.hline(),\n  [|],\n  [c],"),
        "{out}"
    );
}

/// Issue #18: the first row becomes the header row and back.
#[test]
fn header_rows_turn_on_and_off() {
    let src = "#table(columns: 2, [Name], [Age], [Ann], [32])\n";
    let on = after(src, 1, 1, C::Header);
    assert_eq!(
        on,
        "#table(columns: 2, table.header([Name], [|Age]), [Ann], [32])\n"
    );
    let on = on.replace('|', "");
    assert_eq!(after(&on, 0, 1, C::Header).replace('|', ""), src);
    // The layout in TABLE writes the header with trailing blocks.
    let off = after(TABLE, 0, 0, C::Header);
    assert!(off.contains("  [|Name], [Age],\n  [Ann], [32],"), "{off}");
    let set = "#table(columns: 1, table.header(repeat: false)[A], [b])\n";
    assert_eq!(refused(set, 0, 0, C::Header), EditError::Locked);
}

/// Issue #18: cells merge and split back.
#[test]
fn cells_merge_and_split() {
    let src = "#table(columns: 3, [a], [b], [c], [d], [], [f])\n";
    let right = after(src, 0, 0, C::MergeRight);
    assert_eq!(
        right,
        "#table(columns: 3, table.cell(colspan: 2)[|a b], [c], [d], [], [f])\n"
    );
    let right = right.replace('|', "");
    // A merged cell merges again, and an empty neighbour adds no space.
    let wider = after(&right, 0, 0, C::MergeRight);
    assert!(
        wider.contains("table.cell(colspan: 3)[|a b c], [d]"),
        "{wider}"
    );
    let second = after(&right, 1, 0, C::MergeRight);
    assert!(
        second.contains("[c], table.cell(colspan: 2)[|d], [f]"),
        "{second}"
    );
    assert_eq!(refused(&right, 0, 2, C::MergeRight), EditError::NoNeighbour);
    let split = after(&right, 0, 1, C::Split);
    assert_eq!(split, "#table(columns: 3, [|a b], [], [c], [d], [], [f])\n");
    assert_eq!(refused(src, 0, 0, C::Split), EditError::WrongKind);

    let down = after(src, 0, 0, C::MergeDown);
    assert_eq!(
        down,
        "#table(columns: 3, table.cell(rowspan: 2)[|a d], [b], [c], [], [f])\n"
    );
    let down = down.replace('|', "");
    let split = after(&down, 1, 0, C::Split);
    assert_eq!(split, "#table(columns: 3, [|a d], [b], [c], [], [], [f])\n");
    assert_eq!(refused(&down, 0, 0, C::MergeRight), EditError::Merged);
    // The heading and the row under it are apart.
    assert_eq!(refused(TABLE, 0, 0, C::MergeDown), EditError::NoNeighbour);
    let head = after(TABLE, 0, 0, C::MergeRight);
    assert!(
        head.contains("table.header(table.cell(colspan: 2)[|Name Age]),\n"),
        "{head}"
    );
    // A list keeps to its lines, and code keeps its sign.
    let odd = "#table(columns: 3, [x], [\n  - y\n], strong[z])\n";
    let out = after(odd, 0, 0, C::MergeRight);
    assert!(out.contains("[|x\n\n  - y\n], strong"), "{out}");
    let out = after(odd, 0, 1, C::MergeRight);
    assert!(out.contains("- y\n\n#strong[z]]"), "{out}");
}

#[test]
fn columns_stand_to_one_side() {
    assert_eq!(
        cells(TABLE, 1, 1, C::AlignRight),
        "2,\n  align: (auto, right),\n  table.header[Name][Age],\n  [Ann], [|32],\n  [Bo], [41],\n)\n"
    );
    let inline = "#table(columns: 2, align: center + horizon, [a], [b])\n";
    assert_eq!(
        after(inline, 0, 0, C::AlignLeft),
        "#table(columns: 2, align: (left + horizon, center + horizon), [|a], [b])\n"
    );
    // A cell with a side of its own goes along.
    let own = "#table(columns: 2, table.cell(align: right + top, fill: red)[a], [b])\n";
    assert_eq!(
        after(own, 0, 0, C::AlignCentre),
        "#table(columns: 2, align: (center, auto), table.cell(align: center + top, fill: red)[|a], [b])\n"
    );
    let worked = "#table(columns: 1, align: (x, y) => left, [a])\n";
    assert_eq!(refused(worked, 0, 0, C::AlignRight), EditError::Locked);
}

#[test]
fn rows_are_sorted_by_a_column() {
    let src = "#table(\n  columns: 2,\n  table.header[Port][Boats],\n  [dover], [1,200],\n  [Cowes], [],\n  [Hull], [90],\n)\n";
    let out = cells(src, 1, 1, C::SortUp);
    assert!(
        out.ends_with("[Hull], [90],\n  [dover], [|1,200],\n  [Cowes], [],\n)\n"),
        "{out}"
    );
    let out = cells(src, 0, 1, C::SortDown);
    assert!(
        out.contains("[|Boats],\n  [dover], [1,200],\n  [Hull], [90],\n  [Cowes]"),
        "{out}"
    );
    let out = cells(src, 3, 0, C::SortUp);
    assert!(
        out.contains("[Cowes], [],\n  [dover], [1,200],\n  [|Hull], [90],"),
        "{out}"
    );
    assert_eq!(refused(MERGED, 1, 0, C::SortUp), EditError::Merged);
}

#[test]
fn grids_work_too_and_odd_tables_are_refused() {
    let src = "#grid(\n  columns: 2,\n  [a], [b],\n)\n";
    let out = after(src, 0, 0, C::RowBelow);
    assert!(out.contains("[a], [b],\n  [|], [],\n)"), "{out}");
    let out = after(src, 0, 0, C::MergeRight);
    assert!(out.contains("grid.cell(colspan: 2)[|a b],\n)"), "{out}");
    for odd in [
        "#table(\n  columns: n,\n  [a], [b],\n)\n",
        "#table(\n  columns: 2,\n  ..rows,\n)\n",
        "#table(\n  columns: 2,\n  table.cell(x: 1)[a], [b],\n)\n",
        "#table(\n  columns: 2,\n  table.cell(colspan: 3)[a],\n)\n",
    ] {
        assert_eq!(refused(odd, 0, 0, C::RowBelow), EditError::Locked, "{odd}");
    }
    // Typst leaves the end of the last row empty, and so it is filled.
    let short = "#table(\n  columns: 2,\n  [a], [b],\n  [c],\n)\n";
    let out = after(short, 1, 0, C::RowBelow);
    assert!(out.contains("[c], [],\n  [|], [],\n)"), "{out}");
}

#[test]
fn a_footer_follows_its_columns() {
    let src = "#table(\n  columns: 2,\n  [a], [b],\n  table.footer[Sum][2],\n)\n";
    let out = after(src, 0, 0, C::ColumnRight);
    assert!(
        out.contains("[b], [|a],\n  table.footer[2][Sum],\n)"),
        "{out}"
    );
    let out = after(src, 0, 0, C::RowBelow);
    assert!(
        out.contains("[a], [b],\n  [|], [],\n  table.footer"),
        "{out}"
    );
}

#[test]
fn cells_in_brackets_behind_the_call_go_among_the_others() {
    let src = "#table(columns: 2)[a][b][c][d]\n";
    assert_eq!(
        after(src, 1, 0, C::RowBelow),
        "#table(columns: 2, [a], [b], [c], [d], [|], [])\n"
    );
    let src =
        "#table(\n  columns: 2,\n  table.header(repeat: false)[Name][Age],\n  [Ann], [32],\n)\n";
    assert_eq!(
        after(src, 1, 1, C::ColumnAfter),
        "#table(\n  columns: 3,\n  table.header(repeat: false, [Name], [Age], []),\n  [Ann], [32], [|],\n)\n"
    );
    // A cell that is a call of its own stays one.
    let src = "#table(columns: 1, link(\"https://a.org\")[a], [b])\n";
    let out = after(src, 1, 0, C::RowUp);
    assert!(out.contains("[|b], link(\"https://a.org\")[a])"), "{out}");
}

#[test]
fn a_header_under_other_rows_is_left_alone() {
    let src = "#table(columns: 2, [Title], [], table.header[A][B], [1], [2])\n";
    for change in [C::RowBelow, C::AlignRight, C::ColumnAfter] {
        assert_eq!(refused(src, 0, 0, change), EditError::Locked);
    }
    let src = "#table(columns: 1, table.footer[A], [1])\n";
    assert_eq!(refused(src, 0, 0, C::RowBelow), EditError::Locked);
    let doc = open(src);
    let at = src.find("[1").unwrap() + 1;
    assert!(doc.fill_cells(at, &[(0, 0, "x".into())]).is_err());
}

#[test]
fn a_header_with_lines_stays_as_written() {
    let src = "#table(\n  columns: 2,\n  table.header([A], [B], table.hline()),\n  [1], [2],\n)\n";
    let out = after(src, 1, 0, C::RowBelow);
    assert!(
        out.contains("table.header([A], [B], table.hline()),\n  [1], [2],\n  [|], [],\n)"),
        "{out}"
    );
    let out = after(src, 0, 1, C::AlignRight);
    assert!(
        out.contains("table.header([A], [|B], table.hline())"),
        "{out}"
    );
    // A column would have to go in the header too.
    assert_eq!(refused(src, 1, 0, C::ColumnAfter), EditError::Locked);
    assert_eq!(refused(src, 0, 0, C::Header), EditError::Locked);
}

#[test]
fn lines_stay_under_rows_that_are_merged_downwards() {
    let src = "#table(\n  columns: 2,\n  table.cell(rowspan: 2)[a], table.cell(rowspan: 2)[b],\n  table.hline(),\n  [c], [d],\n)\n";
    let out = after(src, 2, 1, C::RowBelow);
    assert!(
        out.contains("[b],\n  table.hline(),\n  [c], [d],\n  [], [|],"),
        "{out}"
    );
}

/// The table with other lines and shades, and back.
#[track_caller]
fn looks(src: &str, lines: Option<Lines>, shades: Option<Shades>) -> String {
    let mut doc = open(src);
    let shades = shades.map(|s| (s, None));
    let patch = doc.set_table_look(call(&doc), lines, shades, None).unwrap();
    let undo = doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let out = doc.source().to_string();
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src);
    out
}

#[test]
fn a_table_takes_other_lines_and_shades_and_gives_them_up() {
    let ruled = looks(TABLE, Some(Lines::Across), None);
    assert!(
        ruled.contains("  columns: 2,\n  stroke: (x: none, y: 0.5pt),\n  table.header"),
        "{ruled}"
    );
    let both = looks(&ruled, Some(Lines::Top), Some(Shades::Rows));
    assert!(
        both.contains("  stroke: (_, y) => if y == 0 { (bottom: 0.5pt) },\n"),
        "{both}"
    );
    assert!(
        both.contains("\n  fill: (_, y) => if y > 0 and calc.even(y) { luma(242) },\n"),
        "{both}"
    );
    let back = looks(&both, Some(Lines::Document), Some(Shades::Document));
    assert_eq!(back, TABLE);
    // On one line, and without columns.
    let short = "#table(columns: 2, [a], [b])";
    assert_eq!(
        looks(short, Some(Lines::None), None),
        "#table(columns: 2, stroke: none, [a], [b])"
    );
    assert_eq!(
        looks("#table([a], [b])", Some(Lines::None), None),
        "#table([a], [b], stroke: none)"
    );
    // The lines of single cells go with those of the table.
    let single = "#table(columns: 2, stroke: none, table.cell(stroke: (bottom: 0.5pt), fill: red)[a], table.cell(stroke: (right: 0.5pt))[b])";
    let view = format!("{:?}", open(single).view());
    assert!(!view.contains("Chip"), "{view}");
    assert_eq!(
        looks(single, Some(Lines::All), None),
        "#table(columns: 2, stroke: 0.5pt, table.cell(fill: red)[a], [b])"
    );
    let nothing = open(TABLE).set_table_look(call(&open(TABLE)), Some(Lines::Document), None, None);
    assert_eq!(nothing.unwrap_err(), EditError::NoNeighbour);
}

#[test]
fn the_rows_get_room_to_write_in() {
    // Issue #487.
    let mut doc = open("#table(columns: 2, stroke: none, [a], [])");
    let patch = doc.set_table_look(call(&doc), None, None, Some(Room::Write));
    doc.apply(&patch.unwrap()).unwrap();
    let roomy = "#table(columns: 2, inset: (y: 14pt), stroke: none, [a], [])";
    assert_eq!(doc.source(), roomy);
    assert!(!format!("{:?}", doc.view()).contains("Chip"));
    let patch = doc.set_table_look(call(&doc), None, None, Some(Room::Document));
    doc.apply(&patch.unwrap()).unwrap();
    assert_eq!(doc.source(), "#table(columns: 2, stroke: none, [a], [])");
    // By most of the rows: a heading may be lower than those under it.
    let rows = |points: &[f64]| points.iter().map(|p| Some(*p)).collect::<Vec<_>>();
    assert_eq!(Room::of(&rows(&[12.0, 34.0, 34.0])), Room::Write);
    assert_eq!(Room::of(&rows(&[24.0, 24.0])), Room::More);
    assert_eq!(Room::of(&[None, Some(40.0), None]), Room::Document);
    assert_eq!(Room::of(&[]), Room::Document);
}

#[test]
fn the_editor_can_read_the_lines_it_wrote() {
    let own = looks(TABLE, Some(Lines::Top), Some(Shades::Both));
    let view = format!("{:?}", open(&own).view());
    assert!(!view.contains("Chip"), "{view}");
    let by_hand = own.replace("y == 0 { luma", "y == 1 { luma");
    let view = format!("{:?}", open(&by_hand).view());
    assert!(view.contains("Chip { name: Some(\"fill\")"), "{view}");
}

#[test]
fn cells_take_a_colour_and_keep_the_rest() {
    let fill = |src: &str, rows, columns, colour| {
        let mut doc = open(src);
        let block = CellBlock { rows, columns };
        let patch = doc.fill_behind(call(&doc), block, colour).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        doc.source().to_string()
    };
    let red = fill(MERGED, [0, 2], [0, 1], Some([255, 0, 16]));
    assert!(
        red.contains("table.header(table.cell(colspan: 2, fill: rgb(\"#ff0010\"))[When], [Boats])"),
        "{red}"
    );
    assert!(
        red.contains("table.cell(rowspan: 2, fill: rgb(\"#ff0010\"))[2024], table.cell(fill: rgb(\"#ff0010\"))[May], [12]"),
        "{red}"
    );
    assert_eq!(fill(&red, [0, 2], [0, 1], None), MERGED);
}

#[test]
fn a_new_column_gets_a_fair_share_of_the_room() {
    let table = |widths: &str| format!("#table(\n  columns: {widths},\n  [a], [b],\n)\n");
    let widths = |from: &str, change| {
        let out = after(&table(from), 0, 1, change);
        let start = out.find("columns: ").unwrap() + 9;
        out[start..out.find(",\n").unwrap()].to_owned()
    };
    // As wide as the others, whatever they are counted in (issue #431).
    let one = C::ColumnAfter;
    assert_eq!(widths("(1fr, 1fr)", one), "(1fr, 1fr, 1fr)");
    assert_eq!(widths("(1.5fr, 0.5fr)", one), "(1.5fr, 0.5fr, 1fr)");
    assert_eq!(widths("(40%, 20%)", one), "(26.67%, 13.33%, 20%)");
    assert_eq!(widths("(auto, 1fr)", one), "(auto, 1fr, auto)");
    assert_eq!(widths("(3cm, 2cm)", one), "(3cm, 2cm, auto)");

    // As wide as the text, and only as wide as the words.
    assert_eq!(widths("2", C::Wide), "(1fr, 1fr)");
    assert_eq!(widths("(auto, 4cm)", C::Wide), "(1fr, 1fr)");
    assert_eq!(widths("(45%, 15%)", C::Wide), "(1.5fr, 0.5fr)");
    assert_eq!(widths("(1.5fr, 0.5fr)", C::Fit), "2");
    let refused = |from: &str, change| refused(&table(from), 0, 1, change);
    assert_eq!(refused("(auto, 1fr)", C::Wide), EditError::WrongKind);
    assert_eq!(refused("2", C::Fit), EditError::WrongKind);
    assert_eq!(refused("2 * 1", C::Wide), EditError::Locked);
}

/// Issue #564.
#[test]
fn a_table_is_shaded_in_a_colour_and_in_another() {
    let blue = Some([0x1f, 0x3a, 0x5f]);
    let mut doc = open(TABLE);
    let mut look = |shades, colour| {
        let patch = doc.set_table_look(call(&doc), None, Some((shades, colour)), None);
        doc.apply(&patch.unwrap()).unwrap();
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        doc.source().to_string()
    };
    let both = look(Shades::Both, blue);
    let fill = "\n  fill: (_, y) => if y == 0 { rgb(\"#1f3a5f\") } else if calc.even(y) { rgb(\"#1f3a5f\").lighten(80%) },\n";
    assert!(both.contains(fill), "{both}");
    let gold = look(Shades::Rows, Some([0xf2, 0xc1, 0x4e]));
    let fill = "\n  fill: (_, y) => if y > 0 and calc.even(y) { rgb(\"#f2c14e\").lighten(80%) },\n";
    assert!(gold.contains(fill), "{gold}");
    assert!(look(Shades::Top, None).contains("if y == 0 { luma(225) },"));
    assert_eq!(look(Shades::Document, blue), TABLE);
    assert_eq!(
        Shades::Both.behind(2, blue),
        Some(quoin_source::pale([0x1f, 0x3a, 0x5f]))
    );
    assert_eq!(quoin_source::pale([0, 0x3a, 0xff]), [0xcc, 0xd8, 0xff]);
}
