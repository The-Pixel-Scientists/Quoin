// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures side by side (issue #370).

use quoin_source::{Config, Document, EditError, RowChange};

const LOW: &str = "#figure(\n  image(\"low.png\", alt: \"Low\"),\n  caption: [Low water],\n) <low>";
const HIGH: &str = "#figure(\n  image(\"high.png\"),\n  caption: [High water],\n) <high>";
const ROW: &str = "#grid(
  columns: (1fr, 1fr),
  gutter: 1em,
  [#figure(
    image(\"low.png\", alt: \"Low\"),
    caption: [Low water],
  ) <low>],
  [#figure(
    image(\"high.png\"),
    caption: [High water],
  ) <high>],
)";

fn open(source: &str) -> Document {
    Document::open(source, Config::default())
}

/// The cursor goes to the end of a caption, where there is one.
fn at_a_caption(doc: &Document, caret: Option<usize>) {
    let after = caret.map(|at| &doc.source()[at..]);
    assert!(after.is_none_or(|a| a.starts_with(']')), "{after:?}");
}

/// The last block of `source` that is a picture, put beside the one above.
fn beside(source: &str) -> Result<String, EditError> {
    let mut doc = open(source);
    let block = doc
        .blocks()
        .iter()
        .rposition(|b| source[b.range.clone()].starts_with('#'))
        .unwrap();
    let (patch, caret) = doc.put_beside(block)?;
    doc.apply_locked(&patch)?;
    at_a_caption(&doc, caret);
    Ok(doc.source().to_string())
}

fn change(source: &str, file: &str, change: RowChange) -> Result<String, EditError> {
    let mut doc = open(source);
    let call = doc
        .picture_uses()
        .into_iter()
        .find(|p| p.path == file)
        .unwrap()
        .range;
    let (patch, caret) = doc.change_row(call, change)?;
    doc.apply_locked(&patch)?;
    at_a_caption(&doc, caret);
    Ok(doc.source().to_string())
}

#[test]
fn two_pictures_go_side_by_side_and_apart_again() {
    let apart = format!("One.\n\n{LOW}\n\n{HIGH}\n\nTwo.\n");
    let together = format!("One.\n\n{ROW}\n\nTwo.\n");
    assert_eq!(beside(&apart).unwrap(), together);
    for file in ["low.png", "high.png"] {
        assert_eq!(change(&together, file, RowChange::Out).unwrap(), apart);
    }
}

#[test]
fn a_row_takes_up_to_four() {
    let third = "#image(\"three.png\")";
    let three = beside(&format!("{ROW}\n\n{third}\n")).unwrap();
    assert!(three.contains("columns: (1fr, 1fr, 1fr),"), "{three}");
    assert!(three.contains("  [#image(\"three.png\")],\n)"), "{three}");
    // One that goes over a row is the first in it.
    let first = beside(&format!("{third}\n\n{ROW}")).unwrap();
    assert!(
        first.contains("1em,\n  [#image(\"three.png\")],\n  [#figure("),
        "{first}"
    );
    let four = beside(&format!("{three}\n#image(\"four.png\")\n")).unwrap();
    assert!(four.contains("columns: (1fr, 1fr, 1fr, 1fr),"), "{four}");
    let five = beside(&format!("{four}\n#image(\"five.png\")\n"));
    assert_eq!(five, Err(EditError::OutOfBounds));
}

#[test]
fn a_picture_loses_its_width_and_its_place_on_the_page() {
    let wide = "#figure(image(\"a.png\", width: 50%, height: 3cm), placement: auto, scope: \"parent\", caption: [A])";
    let side = "#align(right, image(\"b.png\", width: 6cm))";
    let made = beside(&format!("{wide}\n\n{side}")).unwrap();
    assert!(
        made.contains("[#figure(image(\"a.png\"), caption: [A])]"),
        "{made}"
    );
    assert!(made.contains("[#align(right, image(\"b.png\"))]"), "{made}");
}

#[test]
fn pictures_change_places_and_go() {
    let swapped = change(ROW, "high.png", RowChange::Left).unwrap();
    let at = |file: &str| swapped.find(file).unwrap();
    assert!(at("high.png") < at("low.png"), "{swapped}");
    assert_eq!(change(&swapped, "high.png", RowChange::Right).unwrap(), ROW);
    assert_eq!(
        change(ROW, "low.png", RowChange::Left),
        Err(EditError::NoNeighbour)
    );
    assert_eq!(change(ROW, "low.png", RowChange::Remove).unwrap(), HIGH);
}

#[test]
fn a_row_written_by_hand_keeps_what_it_says() {
    let four = "#grid(columns: 2, row-gutter: 2em, image(\"a.png\"), image(\"b.png\"), figure(image(\"c.png\")), [#image(\"d.png\")]) <views>";
    let three = change(four, "b.png", RowChange::Remove).unwrap();
    assert_eq!(
        three,
        "#grid(\n  columns: 2,\n  row-gutter: 2em,\n  [#image(\"a.png\")],\n  [#figure(image(\"c.png\"))],\n  [#image(\"d.png\")],\n) <views>"
    );
}

#[test]
fn what_is_not_a_row_of_pictures_is_left_alone() {
    let words = "#grid(columns: 2, [#image(\"a.png\")], [Words])";
    assert_eq!(
        change(words, "a.png", RowChange::Out),
        Err(EditError::WrongKind)
    );
    assert_eq!(
        beside(&format!("Words.\n\n{HIGH}")),
        Err(EditError::NoNeighbour)
    );
    assert_eq!(
        beside(&format!("{LOW}\n\nWords.\n\n{HIGH}")),
        Err(EditError::NoNeighbour)
    );
    // A comment would be lost.
    assert_eq!(
        beside("#image(\"a.png\")\n\n#image(\"b.png\" /* old */)"),
        Err(EditError::Locked)
    );
}

#[test]
fn a_line_end_in_code_stays_as_it_is() {
    let code = "#figure(\n  image(\"a.png\"),\n  caption: [Of `one\ntwo`],\n)";
    let made = beside(&format!("{code}\n\n#image(\"b.png\")")).unwrap();
    assert!(made.contains(&format!("[{code}]")), "{made}");
    assert_eq!(
        change(&made, "a.png", RowChange::Out).unwrap(),
        format!("{code}\n\n#image(\"b.png\")")
    );
}

#[test]
fn a_picture_across_the_columns_loses_that_beside_another() {
    // Both of the last two arguments take the comma between them (#433).
    let wide = "#figure(image(\"b.png\"), caption: [B], placement: auto, scope: \"parent\")";
    let made = beside(&format!("{LOW}\n\n{wide}")).unwrap();
    assert!(
        !made.contains("placement") && !made.contains("scope"),
        "{made}"
    );
    let doc = Document::open(wide, Config::default());
    let at = wide.find("image").unwrap();
    let patch = doc
        .set_across(at..at + "image(\"b.png\")".len(), false)
        .unwrap();
    let mut narrow = wide.to_owned();
    narrow.replace_range(patch.range, &patch.text);
    assert_eq!(narrow, "#figure(image(\"b.png\"), caption: [B], )");
}
