//! Adding and deleting table rows and columns.

use quoin_source::{Config, Document, EditError};

const TABLE: &str = "Intro.\n\n#table(\n  columns: 2,\n  table.header[Name][Age],\n  [Ann], [32],\n  [Bo], [41],\n)\n";

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn call(doc: &Document) -> std::ops::Range<usize> {
    let s = doc.source();
    let start = s.find("#table").or_else(|| s.find("#grid")).unwrap();
    start..s[start..].find("\n)").unwrap() + start + 2
}

fn edit(src: &str, f: impl Fn(&Document) -> Result<quoin_source::Patch, EditError>) -> String {
    let mut doc = open(src);
    let patch = f(&doc).unwrap();
    let undo = doc
        .apply(&patch)
        .unwrap_or_else(|e| panic!("{e:?}: {patch:?}"));
    assert_eq!(doc.error_count(), 0);
    let after = doc.source().to_string();
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src, "undo restores the table");
    after
}

#[test]
fn rows_are_added_on_their_own_lines() {
    let out = edit(TABLE, |d| d.table_add_row(call(d), Some(0)));
    assert_eq!(
        out,
        "Intro.\n\n#table(\n  columns: 2,\n  table.header[Name][Age],\n  [Ann], [32],\n  [], [],\n  [Bo], [41],\n)\n"
    );
    let out = edit(TABLE, |d| d.table_add_row(call(d), None));
    assert!(
        out.contains("table.header[Name][Age],\n  [], [],\n  [Ann]"),
        "{out}"
    );
    let out = edit(TABLE, |d| d.table_add_row(call(d), Some(1)));
    assert!(out.contains("[Bo], [41],\n  [], [],\n)"), "{out}");
}

#[test]
fn rows_are_added_inline_when_written_inline() {
    let src = "#table(columns: 2, [a], [b], [c], [d])\n";
    let mut doc = open(src);
    let call = 0..src.find(")\n").unwrap() + 1;
    let p = doc.table_add_row(call, Some(0)).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(
        doc.source(),
        "#table(columns: 2, [a], [b], [], [], [c], [d])\n"
    );
}

#[test]
fn rows_are_deleted() {
    let out = edit(TABLE, |d| d.table_delete_row(call(d), 0));
    assert!(
        out.contains("table.header[Name][Age],\n  [Bo], [41],\n)"),
        "{out}"
    );
    let out = edit(TABLE, |d| d.table_delete_row(call(d), 1));
    assert!(out.contains("[Ann], [32],\n)"), "{out}");
    let doc = open(TABLE);
    assert_eq!(
        doc.table_delete_row(call(&doc), 2).unwrap_err(),
        EditError::OutOfBounds
    );
}

#[test]
fn columns_are_added_and_deleted() {
    let out = edit(TABLE, |d| d.table_add_column(call(d), Some(0)));
    assert!(out.contains("columns: 3,"), "{out}");
    assert!(out.contains("[Ann], [], [32],\n  [Bo], [], [41],"), "{out}");
    let out = edit(TABLE, |d| d.table_add_column(call(d), None));
    assert!(out.contains("[], [Ann], [32],\n  [], [Bo], [41],"), "{out}");
    let out = edit(TABLE, |d| d.table_delete_column(call(d), 0));
    assert!(out.contains("columns: 1,"), "{out}");
    assert!(out.contains("[32],\n  [41],"), "{out}");
    let out = edit(TABLE, |d| d.table_delete_column(call(d), 1));
    assert!(out.contains("[Ann],\n  [Bo],"), "{out}");
}

#[test]
fn width_arrays_follow_the_columns() {
    let src = "#table(\n  columns: (1fr, auto),\n  [a], [b],\n)\n";
    let out = edit(src, |d| d.table_add_column(call(d), Some(1)));
    assert!(out.contains("columns: (1fr, auto, auto),"), "{out}");
    assert!(out.contains("[a], [b], [],"), "{out}");
    let out = edit(src, |d| d.table_delete_column(call(d), 1));
    assert!(out.contains("columns: (1fr,),"), "{out}");
    assert!(out.contains("[a],\n)"), "{out}");
}

#[test]
fn grids_work_too_and_odd_tables_are_refused() {
    let src = "#grid(\n  columns: 2,\n  [a], [b],\n)\n";
    let out = edit(src, |d| d.table_add_row(call(d), Some(0)));
    assert!(out.contains("[a], [b],\n  [], [],\n)"), "{out}");

    let merged = "#table(\n  columns: 2,\n  table.cell(colspan: 2)[a],\n)\n";
    let doc = open(merged);
    assert_eq!(
        doc.table_add_row(call(&doc), Some(0)).unwrap_err(),
        EditError::Locked
    );

    let computed = "#table(\n  columns: n,\n  [a], [b],\n)\n";
    let doc = open(computed);
    assert!(doc.table_add_row(call(&doc), Some(0)).is_err());

    let one = "#table(\n  columns: 1,\n  [a],\n)\n";
    let doc = open(one);
    assert_eq!(
        doc.table_delete_column(call(&doc), 0).unwrap_err(),
        EditError::NoNeighbour
    );
}

#[test]
fn a_table_with_no_body_rows_gets_its_first() {
    let src = "#table(columns: 2, table.header[A][B])\n";
    let mut doc = open(src);
    let call = 0..src.find(")\n").unwrap() + 1;
    let p = doc.table_add_row(call, None).unwrap();
    doc.apply(&p).unwrap();
    assert_eq!(
        doc.source(),
        "#table(columns: 2, table.header[A][B], [], [])\n"
    );
}

/// Issue #18: the first row becomes the header row and back.
#[test]
fn header_rows_turn_on_and_off() {
    let plain = "#table(columns: 2, [Name], [Age], [Ann], [32])\n";
    let src = format!("Intro.\n\n{plain}");
    let call = |d: &Document| {
        let s = d.source();
        let start = s.find("#table").unwrap();
        start..s.trim_end().len()
    };
    let on = edit(&src, |d| d.table_set_header(call(d), true));
    assert!(
        on.ends_with("#table(columns: 2, table.header([Name], [Age]), [Ann], [32])\n"),
        "{on}"
    );
    let off = edit(&on, |d| d.table_set_header(call(d), false));
    assert_eq!(off, src);
    // The layout in TABLE writes the header with trailing blocks.
    let off = edit(TABLE, |d| d.table_set_header(call(d), false));
    assert!(off.contains("  [Name], [Age],\n  [Ann], [32],"), "{off}");
    // A second header is refused, and so is unwrapping one with settings.
    let doc = open(TABLE);
    assert_eq!(
        doc.table_set_header(call(&doc), true),
        Err(EditError::WrongKind)
    );
    let doc = open("#table(columns: 1, table.header(repeat: false)[A], [b])\n");
    let c = 0..doc.source().trim_end().len();
    assert_eq!(doc.table_set_header(c, false), Err(EditError::Locked));
}

/// Issue #18: cells merge to the right and split back.
#[test]
fn cells_merge_and_split() {
    let src = "#table(columns: 3, [a], [b], [c], [d], [], [f])\n";
    let call = |d: &Document| 0..d.source().trim_end().len();
    let merged = edit(src, |d| d.table_merge_right(call(d), 0, 0));
    assert_eq!(
        merged,
        "#table(columns: 3, table.cell(colspan: 2)[a b], [c], [d], [], [f])\n"
    );
    // A merged cell merges again, and an empty neighbour adds no space.
    let wider = edit(&merged, |d| d.table_merge_right(call(d), 0, 0));
    assert!(
        wider.contains("table.cell(colspan: 3)[a b c], [d]"),
        "{wider}"
    );
    let second_row = edit(&merged, |d| d.table_merge_right(call(d), 1, 0));
    assert!(
        second_row.contains("[c], table.cell(colspan: 2)[d], [f]"),
        "{second_row}"
    );
    // Nothing to the right of the last column.
    let doc = open(&merged);
    assert_eq!(
        doc.table_merge_right(call(&doc), 0, 2),
        Err(EditError::NoNeighbour)
    );
    // Rows and columns refuse a table with merged cells.
    assert_eq!(
        doc.table_add_row(call(&doc), Some(0)),
        Err(EditError::Locked)
    );
    // Split puts the text in the first cell and empties the rest.
    let split = edit(&merged, |d| d.table_split_cell(call(d), 0, 0));
    assert_eq!(split, "#table(columns: 3, [a b], [], [c], [d], [], [f])\n");
    let doc = open(src);
    assert_eq!(
        doc.table_split_cell(call(&doc), 0, 0),
        Err(EditError::WrongKind)
    );
}
