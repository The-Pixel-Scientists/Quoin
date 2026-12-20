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
