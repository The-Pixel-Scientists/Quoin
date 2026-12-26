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
fn an_item_that_moves_counts_as_those_beside_it() {
    // #423: the question after the answers to the last one has a number.
    let mut doc = open("+ Why?\n  - ☑ Tea\n  - ☐ Which\n    - one\n");
    let which = index_of(&doc, "- ☐ Which");
    let p = doc.outdent_item(which).unwrap();
    apply(&mut doc, p);
    assert_eq!(doc.source(), "+ Why?\n  - ☑ Tea\n+ Which\n  - one\n");
    // Back under the answers, it is one of them again.
    let p = doc.indent_item(which).unwrap();
    apply(&mut doc, p);
    assert_eq!(doc.source(), "+ Why?\n  - ☑ Tea\n  - ☐ Which\n    - one\n");
    // The first in stays as it is.
    let mut doc = open("+ One\n+ Two\n");
    let p = doc.indent_item(index_of(&doc, "+ Two")).unwrap();
    apply(&mut doc, p);
    assert_eq!(doc.source(), "+ One\n  + Two\n");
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

/// Has the list with the item `at` count with `form`, such as `(a)`.
fn count(doc: &mut Document, at: &str, form: &str) {
    let block = index_of(doc, at);
    let sign = form.find(|c: char| c.is_alphanumeric()).unwrap();
    let (before, rest) = form.split_at(sign);
    let mut rest = rest.chars();
    let sign = rest.next().unwrap();
    let was = doc.blocks()[block].range.start;
    let made = doc.set_counting(block, sign, before, rest.as_str());
    let (patch, moved) = made.unwrap();
    apply(doc, patch);
    // The words the cursor is in are where the answer says.
    assert!(doc.source()[was.saturating_add_signed(moved)..].starts_with(at));
}

#[test]
fn a_list_counts_its_own_way_and_those_after_it_as_before() {
    let src = "Words\n+ one\n  + in\n    + deep\n+ two\n\nMore\n\n+ three\n";
    let mut doc = open(src);
    count(&mut doc, "+ one", "(a)");
    let lettered = "Words\n\n#set enum(numbering: \"(a.1)\")\n\n+ one\n  + in\n    + deep\n+ two\n\n#set enum(numbering: \"1.\")\n\nMore\n\n+ three\n";
    assert_eq!(doc.source(), lettered);
    count(&mut doc, "+ in", "i.");
    let both = lettered.replace("(a.1)", "a.i.1.");
    assert_eq!(doc.source(), both);
    // The last list on the page needs nothing after it.
    count(&mut doc, "+ three", "I.");
    let all = both.replace("+ three", "#set enum(numbering: \"I.\")\n\n+ three");
    assert_eq!(doc.source(), all);
    // Back again, with nothing left over.
    count(&mut doc, "+ three", "1.");
    assert_eq!(doc.source(), both);
    count(&mut doc, "+ in", "1.");
    count(&mut doc, "+ one", "1.");
    assert_eq!(doc.source(), src.replace("Words\n", "Words\n\n"));
}

#[test]
fn a_list_that_counts_its_own_way_minds_what_is_around_it() {
    // Bullets do not count as a level, and an indented list stays in line.
    let mut doc = open("  - dot\n    + one\n  - dot\n");
    count(&mut doc, "+ one", "A)");
    assert_eq!(
        doc.source(),
        "#set enum(numbering: \"A)\")\n\n  - dot\n    + one\n  - dot\n"
    );
    // A rule that says more than this is left alone.
    let more = "#set enum(numbering: \"a)\", indent: 1em)\n\n+ one\n";
    let mut doc = open(more);
    count(&mut doc, "+ one", "1.");
    assert_eq!(
        doc.source(),
        more.replace("+ one", "#set enum(numbering: \"1.\")\n\n+ one")
    );
    // Lists in a table or another file count on as well, in a way of the
    // document's own too.
    let src = "#set enum(numbering: n => [#n:])\n\nWords\n\n+ one\n\n#include \"two.typ\"\n";
    let mut doc = open(src);
    count(&mut doc, "+ one", "a.");
    assert_eq!(
        doc.source(),
        src.replace(
            "+ one",
            "#set enum(numbering: \"a.\")\n\n+ one\n\n#set enum(numbering: n => [#n:])"
        )
    );
    let doc = open("- dot\n\n+ one\n");
    let refused = |block, sign, after| doc.set_counting(block, sign, "", after).err();
    assert_eq!(refused(0, 'a', "."), Some(EditError::WrongKind));
    assert_eq!(refused(2, 'x', "."), Some(EditError::WrongKind));
    assert_eq!(refused(2, 'a', "\""), Some(EditError::WrongKind));
}

/// Has the item `at` count as `number`.
fn number(doc: &mut Document, at: &str, number: usize) {
    let block = index_of(doc, at);
    let start = doc.blocks()[block].range.start;
    let words = at.split_once(' ').unwrap().1;
    let was = start + at.len() - words.len();
    let (patch, moved) = doc.set_number(block, number).unwrap();
    apply(doc, patch);
    // The words the cursor is in are where the answer says.
    assert!(doc.source()[was.saturating_add_signed(moved)..].starts_with(words));
}

#[test]
fn a_list_counts_from_another_number() {
    let src = "+ one\n+ two\n  + in\n  + also\n+ three\n\nWords\n\n+ four\n+ five\n";
    let mut doc = open(src);
    number(&mut doc, "+ four", 4);
    assert_eq!(doc.source(), src.replace("+ four", "4. four"));
    number(&mut doc, "4. four", 12);
    assert_eq!(doc.source(), src.replace("+ four", "12. four"));
    // The number it would have anyway needs no writing.
    number(&mut doc, "12. four", 1);
    assert_eq!(doc.source(), src);
    // One further down, and one in another.
    number(&mut doc, "+ three", 7);
    number(&mut doc, "+ also", 0);
    let both = src
        .replace("+ three", "7. three")
        .replace("+ also", "0. also");
    assert_eq!(doc.source(), both);
    number(&mut doc, "0. also", 2);
    number(&mut doc, "7. three", 3);
    assert_eq!(doc.source(), src);
}

#[test]
fn numbers_that_are_written_out_move_together() {
    let mut doc = open("1. one\n2. two\n  1. in\n3. three\n+ four\n5. five\n9. nine\n10. ten\n");
    number(&mut doc, "1. one", 6);
    assert_eq!(
        doc.source(),
        "6. one\n7. two\n  1. in\n8. three\n+ four\n10. five\n9. nine\n10. ten\n"
    );
    // After a dot a list counts afresh.
    let mut doc = open("4. one\n- dot\n1. two\n2. three\n");
    number(&mut doc, "1. two", 5);
    assert_eq!(doc.source(), "4. one\n- dot\n5. two\n6. three\n");
    number(&mut doc, "5. two", 1);
    assert_eq!(doc.source(), "4. one\n- dot\n+ two\n2. three\n");

    let doc = open("Words\n\n+ one\n");
    let refused = |block, number| doc.set_number(block, number).err();
    let one = index_of(&doc, "+ one");
    assert_eq!(refused(0, 2), Some(EditError::WrongKind));
    assert_eq!(refused(one, 10_000), Some(EditError::WrongKind));
    assert_eq!(refused(99, 2), Some(EditError::OutOfBounds));
}
