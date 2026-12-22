//! Nested list items: their own blocks, Enter, Tab and Shift+Tab.

use quoin_source::{BlockKind, Config, Document, EditError};

const LIST: &str = "- one\n  - nested *b*\n  - two\n    + deep\n- three\n";

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

/// (text of the block, depth) for each item.
fn items(doc: &Document) -> Vec<(String, usize)> {
    doc.blocks()
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::ListItem | BlockKind::EnumItem))
        .map(|b| (doc.source()[b.range.clone()].to_string(), b.depth))
        .collect()
}

fn index_of(doc: &Document, text: &str) -> usize {
    doc.blocks()
        .iter()
        .position(|b| &doc.source()[b.range.clone()] == text)
        .unwrap_or_else(|| panic!("no block {text:?}"))
}

fn apply(doc: &mut Document, patch: quoin_source::Patch) {
    let before = doc.source().to_string();
    let undo = doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0);
    let mut back = doc.clone();
    back.apply(&undo).unwrap();
    assert_eq!(back.source(), before);
}

#[test]
fn nested_items_are_blocks_with_a_depth() {
    let doc = open(LIST);
    assert_eq!(
        items(&doc),
        vec![
            ("- one".into(), 0),
            ("- nested *b*".into(), 1),
            ("- two".into(), 1),
            ("+ deep".into(), 2),
            ("- three".into(), 0),
        ]
    );
    let depths: Vec<usize> = doc
        .view()
        .iter()
        .filter(|b| !b.inlines.is_empty())
        .map(|b| b.depth)
        .collect();
    assert_eq!(depths, vec![0, 1, 1, 2, 0]);
}

#[test]
fn an_item_with_text_after_its_nested_items_stays_whole() {
    let src = "- one\n  - nested\n\n  more of one\n";
    let doc = open(src);
    assert_eq!(doc.blocks()[0].range, 0..src.trim_end().len());
}

#[test]
fn enter_in_a_nested_item_keeps_its_indent() {
    let mut doc = open(LIST);
    let at = doc.source().find("two").unwrap() + 3;
    let p = doc.split_block(at).unwrap();
    apply(&mut doc, p);
    assert!(
        doc.source().contains("  - two\n  - \n    + deep"),
        "{}",
        doc.source()
    );
}

#[test]
fn tab_nests_an_item_and_its_children() {
    let mut doc = open(LIST);
    let i = index_of(&doc, "- two");
    let p = doc.indent_item(i).unwrap();
    apply(&mut doc, p);
    assert_eq!(
        doc.source(),
        "- one\n  - nested *b*\n    - two\n      + deep\n- three\n"
    );
    assert_eq!(items(&doc)[2], ("- two".into(), 2));

    // The first item has nothing to nest under.
    let doc = open(LIST);
    assert_eq!(doc.indent_item(0).unwrap_err(), EditError::NoNeighbour);
}

#[test]
fn shift_tab_brings_an_item_and_its_children_out() {
    let mut doc = open(LIST);
    let i = index_of(&doc, "- two");
    let p = doc.outdent_item(i).unwrap();
    apply(&mut doc, p);
    assert_eq!(
        doc.source(),
        "- one\n  - nested *b*\n- two\n  + deep\n- three\n"
    );
    assert_eq!(items(&doc)[2], ("- two".into(), 0));
    assert_eq!(items(&doc)[3], ("+ deep".into(), 1));

    let doc = open(LIST);
    assert_eq!(doc.outdent_item(0).unwrap_err(), EditError::WrongKind);
}

#[test]
fn typing_in_a_nested_item_stays_in_it() {
    let mut doc = open(LIST);
    let at = doc.source().find("deep").unwrap() + 4;
    let p = doc.insert_text(at, " water").unwrap();
    apply(&mut doc, p);
    assert_eq!(items(&doc)[3], ("+ deep water".into(), 2));
}

#[test]
fn an_item_of_two_paragraphs_moves_whole() {
    let mut doc = open("- One\n  - Two\n\n    more\n- Three\n");
    let two = doc
        .view()
        .iter()
        .position(|b| b.depth == 1)
        .expect("a nested item");
    let patch = doc.outdent_item(two).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- One\n- Two\n\n  more\n- Three\n");
    let patch = doc.indent_item(two).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- One\n  - Two\n\n    more\n- Three\n");
}
