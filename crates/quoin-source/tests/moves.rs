// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving blocks up and down (issue #224).

use quoin_source::{BlockKind, Config, Document, EditError};

/// Moves the block that starts with `first`, or all from there to the one
/// that starts with `last`, and answers the source with `|` where it is now.
fn moved(source: &str, first: &str, last: &str, up: bool) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let find = |words: &str| {
        let starts = |b: &quoin_source::Block| {
            b.kind != BlockKind::Break && source[b.range.clone()].starts_with(words)
        };
        doc.blocks().iter().position(starts).expect(words)
    };
    let starts = doc.blocks()[find(first)].range.start;
    let (patch, by) = doc.move_blocks(find(first), find(last), up)?;
    let back = doc.apply_locked(&patch)?;
    let mut text = doc.source().to_string();
    doc.apply_locked(&back)?;
    assert_eq!(doc.source(), source);
    text.insert(starts.checked_add_signed(by).unwrap(), '|');
    Ok(text)
}

fn up(source: &str, words: &str) -> Result<String, EditError> {
    moved(source, words, words, true)
}

fn down(source: &str, words: &str) -> Result<String, EditError> {
    moved(source, words, words, false)
}

#[test]
fn a_paragraph_trades_places_with_its_neighbour() {
    let s = "One.\n\nTwo\nlines.\n\nThree.\n";
    assert_eq!(up(s, "Two").unwrap(), "|Two\nlines.\n\nOne.\n\nThree.\n");
    assert_eq!(down(s, "Two").unwrap(), "One.\n\nThree.\n\n|Two\nlines.\n");
    assert_eq!(up(s, "One"), Err(EditError::NoNeighbour));
    assert_eq!(down(s, "Three"), Err(EditError::NoNeighbour));
    // Several go together.
    assert_eq!(
        moved(s, "Two", "Three", true).unwrap(),
        "|Two\nlines.\n\nThree.\n\nOne.\n"
    );
    // An empty paragraph someone left stays where it is.
    assert_eq!(down("One.\n\n\nTwo.", "One").unwrap(), "Two.\n\n\n|One.");
}

#[test]
fn nothing_joins_what_it_lands_beside() {
    let s = "Start.\n= Tides\nHigh.\n\nLow.\n";
    assert_eq!(
        up(s, "High").unwrap(),
        "Start.\n\n|High.\n\n= Tides\n\nLow.\n"
    );
    assert_eq!(
        up(s, "= Tides").unwrap(),
        "|= Tides\nStart.\n\nHigh.\n\nLow.\n"
    );
    assert_eq!(up(s, "Low").unwrap(), "Start.\n= Tides\n|Low.\n\nHigh.\n");
}

#[test]
fn chapters_pictures_and_page_breaks_move_and_rules_do_not() {
    let s = "#import \"look.typ\": look\n#show: look\n\n#include \"a.typ\"\n\n#include \"b.typ\"\n\n#figure(image(\"c.png\"), caption: [C]) <c>\n\n#pagebreak()\n";
    let rules = "#import \"look.typ\": look\n#show: look\n\n";
    assert_eq!(
        up(s, "#include \"b").unwrap(),
        format!(
            "{rules}|#include \"b.typ\"\n\n#include \"a.typ\"\n\n#figure(image(\"c.png\"), caption: [C]) <c>\n\n#pagebreak()\n"
        )
    );
    assert_eq!(
        down(s, "#figure").unwrap(),
        format!(
            "{rules}#include \"a.typ\"\n\n#include \"b.typ\"\n\n#pagebreak()\n\n|#figure(image(\"c.png\"), caption: [C]) <c>\n"
        )
    );
    assert_eq!(up(s, "#include \"a"), Err(EditError::NoNeighbour));
    assert_eq!(down(s, "#show"), Err(EditError::Locked));
    // One further down stays with what it is beside.
    assert_eq!(
        up("One.\n\n#set text(red)\n\nTwo.\n", "Two").unwrap(),
        "|Two.\n\nOne.\n\n#set text(red)\n"
    );
}

#[test]
fn a_list_item_takes_those_under_it() {
    let s = "- a\n  - a1\n  - a2\n- b\n- c\n\nEnd.\n";
    assert_eq!(
        down(s, "- a").unwrap(),
        "- b\n|- a\n  - a1\n  - a2\n- c\n\nEnd.\n"
    );
    assert_eq!(
        up(s, "- b").unwrap(),
        "|- b\n- a\n  - a1\n  - a2\n- c\n\nEnd.\n"
    );
    assert_eq!(
        up(s, "- a2").unwrap(),
        "- a\n  |- a2\n  - a1\n- b\n- c\n\nEnd.\n"
    );
    // One under another stays under it.
    assert_eq!(up(s, "- a1"), Err(EditError::NoNeighbour));
    assert_eq!(down(s, "- a2"), Err(EditError::NoNeighbour));
    // A paragraph goes past the whole list, and an item out of it.
    assert_eq!(
        up(s, "End").unwrap(),
        "|End.\n\n- a\n  - a1\n  - a2\n- b\n- c\n"
    );
    assert_eq!(
        down(s, "- c").unwrap(),
        "- a\n  - a1\n  - a2\n- b\n\nEnd.\n\n|- c\n"
    );
}

#[test]
fn a_comment_goes_with_what_it_is_beside() {
    // One in a paragraph does not end it, whether it is its own line or not.
    let s = "First line\n// note\nsecond line.\n\nThree /* so */ words.\n";
    let turned = "Three /* so */ words.\n\nFirst line\n// note\nsecond line.\n";
    assert_eq!(up(s, "Three").unwrap(), format!("|{turned}"));
    assert_eq!(up(s, "words").unwrap(), turned.replace("words", "|words"));
    assert_eq!(down(s, "First").unwrap(), turned.replace("First", "|First"));
    assert_eq!(
        down(s, "second").unwrap(),
        turned.replace("second", "|second")
    );
    // One above a paragraph, and one on the line of a heading or an item.
    let s = "One.\n\n// about two\nTwo.\n\n= Three // last\n";
    assert_eq!(
        up(s, "Two").unwrap(),
        "// about two\n|Two.\n\nOne.\n\n= Three // last\n"
    );
    assert_eq!(
        down(s, "Two").unwrap(),
        "One.\n\n= Three // last\n\n// about two\n|Two.\n"
    );
    let s = "- a // first\n// about b\n- b\n- c\n\nEnd.\n";
    assert_eq!(
        up(s, "- b").unwrap(),
        "// about b\n|- b\n- a // first\n- c\n\nEnd.\n"
    );
    assert_eq!(
        down(s, "- b").unwrap(),
        "- a // first\n- c\n// about b\n|- b\n\nEnd.\n"
    );
    assert_eq!(
        up(s, "End").unwrap(),
        "|End.\n\n- a // first\n// about b\n- b\n- c\n"
    );
}

#[test]
fn nothing_goes_above_the_names_it_may_use() {
    let s = "One.\n\n// a name\n#let x = [a]\n\nTwo #x.\n";
    let turned = "// a name\n#let x = [a]\n\n|Two #x.\n\nOne.\n";
    assert_eq!(up(s, "Two").unwrap(), turned);
    assert_eq!(
        down(s, "One").unwrap(),
        turned.replace('|', "").replace("One", "|One")
    );
}

#[test]
fn nothing_leaves_its_slot() {
    let s = "#slot(\"title\")\n\nName\n\n#slot(\"body\")\n\nOne.\n\nTwo.\n";
    assert_eq!(up(s, "One"), Err(EditError::NoNeighbour));
    assert_eq!(down(s, "Name"), Err(EditError::NoNeighbour));
    assert_eq!(
        up(s, "Two").unwrap(),
        "#slot(\"title\")\n\nName\n\n#slot(\"body\")\n\n|Two.\n\nOne.\n"
    );
}
