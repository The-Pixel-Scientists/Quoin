// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists and paragraphs in order, and lines into a table and back (#440).

use quoin_source::{Config, Document, EditError, TAB};

fn open(text: &str) -> Document {
    let mut config = Config::default();
    let styles = "[tool.quoin]\nparagraph-styles = [\"note\"]\n";
    config.add_declarations(styles).unwrap();
    Document::open(text.replace('→', TAB), config)
}

fn block(doc: &Document, words: &str) -> usize {
    let at = doc.source().find(words).unwrap();
    doc.blocks()
        .iter()
        .position(|b| b.range.contains(&at))
        .unwrap()
}

/// `text` with what is from the block of `first` to that of `last` in order.
/// The cursor is at the bar, before and after.
fn put(text: &str, first: &str, last: &str, down: bool) -> Result<String, EditError> {
    let at = text.find('|');
    let mut doc = open(&text.replace('|', ""));
    let made = doc.put_in_order(block(&doc, first), block(&doc, last), down)?;
    doc.apply_locked(&made.patch)?;
    let mut out = doc.source().to_string();
    if let Some(at) = at {
        out.insert(made.now(at), '|');
    }
    Ok(out)
}

#[test]
fn a_list_goes_in_order_with_what_is_under_its_items() {
    let list =
        "Bring:\n\n- to|wel\n- Coat\n  - warm\n  - dry\n- boots // both\n- *Éclairs*\n\nEnd.\n";
    assert_eq!(
        put(list, "towel", "towel", false).unwrap(),
        "Bring:\n\n- boots // both\n- Coat\n  - warm\n  - dry\n- *Éclairs*\n- to|wel\n\nEnd.\n"
    );
    // Those further in are a list of their own.
    assert_eq!(
        put(list, "dry", "dry", false).unwrap(),
        list.replace("- warm\n  - dry", "- dry\n  - warm")
    );
    // Only those that are selected.
    assert_eq!(
        put(list, "towel", "Coat", false).unwrap(),
        "Bring:\n\n- Coat\n  - warm\n  - dry\n- to|wel\n- boots // both\n- *Éclairs*\n\nEnd.\n"
    );
}

#[test]
fn a_numbered_list_counts_on_from_the_top() {
    assert_eq!(
        put(
            "9. Pears\n10. Ap|ples\n   and more\n11. Figs\n",
            "Pears",
            "Pears",
            false
        )
        .unwrap(),
        "9. Ap|ples\n   and more\n10. Figs\n11. Pears\n"
    );
    assert_eq!(
        put("+ b\n+ a\n- c\n", "b", "b", false).unwrap(),
        "+ a\n+ b\n- c\n"
    );
    assert_eq!(
        put("+ b\n+ a\n- c\n", "b", "c", false),
        Err(EditError::WrongKind)
    );
    assert_eq!(
        put("- b\n\nWords\n", "b", "b", false),
        Err(EditError::NoNeighbour)
    );
}

#[test]
fn paragraphs_go_in_order_each_with_its_look() {
    let text = "= Sources\n\n#note[Smith, A.]\n\n// check\nBell, *C.*\nand others\n\n#align(center)[Ames]\n";
    assert_eq!(
        put(text, "Smith", "Ames", false).unwrap(),
        "= Sources\n\n#align(center)[Ames]\n\n// check\nBell, *C.*\nand others\n\n#note[Smith, A.]\n"
    );
    assert_eq!(
        put("b\n\n= H\n\na\n", "b", "a", false),
        Err(EditError::WrongKind)
    );
}

/// The table made of the lines from `first` to `last`.
fn table(text: &str, first: &str, last: &str) -> Result<String, EditError> {
    let mut doc = open(text);
    let (patch, caret) = doc.lines_to_table(block(&doc, first), block(&doc, last))?;
    doc.apply(&patch)?;
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    Ok(out)
}

/// The lines made of the only table of `text`.
fn lines(text: &str) -> Result<String, EditError> {
    let mut doc = open(text);
    let start = text.find("table(").unwrap();
    let end = text
        .rfind("\n)")
        .map_or(text.rfind(')').unwrap() + 1, |i| i + 2);
    let end = if text.contains("#figure") {
        text.find("\n  )").unwrap() + 4
    } else {
        end
    };
    let (patch, _) = doc.table_to_lines(&(start..end))?;
    doc.apply_locked(&patch)?;
    Ok(doc.source().replace(TAB, "→"))
}

#[test]
fn lines_with_tabs_become_a_table() {
    let made = "Before.\n\n#table(\n  columns: 3,\n  [|10:00], [*Gates* open], [],\n  [10:30], [\\- to be said], [Quay],\n)\n\nAfter.\n";
    let text =
        "Before.\n\n10:00→*Gates* open\n\n#align(center)[10:30→- to be said→Quay]\n\nAfter.\n";
    // One of them stands for all.
    assert_eq!(table(text, "Gates", "Gates").unwrap(), made);
    assert_eq!(table(text, "10:00", "10:30").unwrap(), made);
    assert_eq!(table(text, "After", "After"), Err(EditError::NoNeighbour));
    // Without a tab it is a row all the same, when it is selected.
    assert!(
        table(text, "Before", "10:30")
            .unwrap()
            .contains("[|Before.], [], [],\n")
    );
    assert_eq!(table("= H\n\na→b\n", "H", "b"), Err(EditError::WrongKind));
}

#[test]
fn a_new_line_in_a_paragraph_is_a_new_row_and_bold_goes_on_in_each_cell() {
    assert_eq!(
        table("*One→two \\\nthree→*four\n", "One", "One").unwrap(),
        "#table(\n  columns: 2,\n  [|*One*], [*two*],\n  [*three*], [four],\n)\n"
    );
}

#[test]
fn a_table_becomes_lines_again() {
    assert_eq!(
        lines("A\n\n#table(\n  columns: 3,\n  table.header([*Time*], [What], []),\n  [10:00], [Gates \\ open], [],\n  [], [], [],\n  table.cell(colspan: 2)[All\n  day], [Quay],\n)\n\nB\n").unwrap(),
        "A\n\n*Time*→What\n\n10:00→Gates open\n\nAll day→Quay\n\nB\n"
    );
    let figure =
        "#figure(\n  table(\n    columns: 2,\n    [a], [b],\n  ),\n  numbering: none,\n)\n";
    assert_eq!(lines(figure).unwrap(), "a→b\n");
    let captioned = figure.replace("numbering: none", "caption: [Prices]");
    assert_eq!(lines(&captioned), Err(EditError::NameTaken));
    for held in ["[a\n\nb]", "[- a]", "[#image(\"a.png\")]"] {
        let text = format!("#table(\n  columns: 2,\n  {held}, [b],\n)\n");
        assert_eq!(lines(&text), Err(EditError::MultiLine), "{held}");
    }
}

#[test]
fn a_tab_in_a_table_or_a_footnote_is_not_the_lines_own() {
    let text = "#quote(block: true)[#figure(table(columns: 1, [A\\u{9}b]))]\n\nTea#footnote[Hot\\u{9}or cold]\\u{9}#underline[1.20\\u{9}each]";
    let made = table(text, "#quote", "Tea").unwrap().replace('|', "");
    assert_eq!(
        made,
        "#table(\n  columns: 3,\n  [#figure(table(columns: 1, [A\\u{9}b]))], [], [],\n  [Tea#footnote[Hot\\u{9}or cold]], [#underline[1.20]], [#underline[each]],\n)"
    );
}

#[test]
fn an_item_without_words_goes_last() {
    let put = |text| put(text, "two", "two", false).unwrap();
    assert_eq!(put("+ two\n+ \n+ one\n"), "+ one\n+ two \n+\n");
    assert_eq!(put("3.\n+ two\n"), "3. two\n+\n");
}
