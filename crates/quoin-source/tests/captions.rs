// SPDX-License-Identifier: AGPL-3.0-or-later
//! Captions put on and taken off (issue #372).

use quoin_source::{Config, Document, EditError};

fn call(source: &str) -> std::ops::Range<usize> {
    let starts = ["image(", "table(", "data-chart("];
    let start = starts.iter().filter_map(|c| source.find(c)).min().unwrap();
    let mut depth = 0;
    let end = source[start..].find(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ')' && depth == 0
    });
    start..start + end.unwrap() + 1
}

/// `source` with a caption, and `|` where its words go.
fn with(source: &str) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let (patch, caret) = doc.add_caption(call(source))?;
    doc.apply_locked(&patch)?;
    let mut text = doc.source().to_string();
    text.insert(caret, '|');
    Ok(text)
}

fn without(source: &str) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let patch = doc.take_caption(call(source))?;
    doc.apply_locked(&patch)?;
    Ok(doc.source().to_string())
}

#[test]
fn a_picture_or_table_gets_a_caption_to_write() {
    for (bare, captioned) in [
        (
            "Words.\n\n#image(\"a.png\")\n\nMore.\n",
            "Words.\n\n#figure(\n  image(\"a.png\"),\n  caption: [|],\n)\n\nMore.\n",
        ),
        // A figure is in the middle by itself.
        (
            "#align(center, image(\"a.png\", width: 50%))\n",
            "#figure(\n  image(\"a.png\", width: 50%),\n  caption: [|],\n)\n",
        ),
        (
            "#table(\n  columns: 2,\n  [a], [b],\n) <t>\n",
            "#figure(\n  table(\n    columns: 2,\n    [a], [b],\n  ),\n  caption: [|],\n) <t>\n",
        ),
        // What had it go without a number goes.
        (
            "#figure(\n  image(\"a.png\"),\n  numbering: none,\n)\n",
            "#figure(\n  image(\"a.png\"),\n  caption: [|],\n)\n",
        ),
        (
            "#figure(numbering: none, image(\"a.png\"))\n",
            "#figure(image(\"a.png\"), caption: [|])\n",
        ),
        (
            "#figure(image(\"a.png\"))\n",
            "#figure(image(\"a.png\"), caption: [|])\n",
        ),
        (
            "#figure(image(\"a.png\"), numbering: none, placement: auto, scope: \"parent\")\n",
            "#figure(image(\"a.png\"), caption: [|], placement: auto, scope: \"parent\")\n",
        ),
        (
            "#figure(\n  data-chart(json(\"/a.json\")),\n  numbering: none,\n  alt: \"Up\",\n)\n",
            "#figure(\n  data-chart(json(\"/a.json\")),\n  caption: [|],\n  alt: \"Up\",\n)\n",
        ),
        // One of a row.
        (
            "#grid(\n  columns: (1fr, 1fr),\n  [#image(\"a.png\")],\n  [#image(\"b.png\")],\n)\n",
            "#grid(\n  columns: (1fr, 1fr),\n  [#figure(\n    image(\"a.png\"),\n    caption: [|],\n  )],\n  [#image(\"b.png\")],\n)\n",
        ),
    ] {
        assert_eq!(with(bare).as_deref(), Ok(captioned));
    }
}

#[test]
fn a_caption_goes_and_can_come_back() {
    let source = "#figure(\n  image(\"a.png\"),\n  caption: [Low *water*],\n) <low>\n";
    let bare = without(source).unwrap();
    assert_eq!(
        bare,
        "#figure(\n  image(\"a.png\"),\n  numbering: none,\n) <low>\n"
    );
    assert_eq!(
        with(&bare).unwrap(),
        "#figure(\n  image(\"a.png\"),\n  caption: [|],\n) <low>\n"
    );
    assert_eq!(
        without("#figure(image(\"a.png\"), numbering: \"I\", caption: [A], placement: top)\n")
            .unwrap(),
        "#figure(image(\"a.png\"), numbering: none, placement: top)\n"
    );
}

#[test]
fn what_would_break_is_refused() {
    let named = "#figure(image(\"a.png\"), caption: [A]) <a>\n\n";
    for points in ["See @a.\n", "See #ref(<a>).\n"] {
        assert_eq!(
            without(&format!("{named}{points}")),
            Err(EditError::Referred)
        );
    }
    assert_eq!(without("#image(\"a.png\")\n"), Err(EditError::WrongKind));
    assert_eq!(with(named), Err(EditError::WrongKind));
    // A picture in a line of words has nowhere to put one.
    assert_eq!(
        with("A #image(\"a.png\") here.\n"),
        Err(EditError::WrongKind)
    );
    assert_eq!(
        without("#figure(image(\"a.png\"), caption: [A /* near */ b])\n"),
        Err(EditError::Locked)
    );
}

fn one(source: &str, on: bool) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let (patch, caret) = doc.one_caption(0, on)?;
    doc.apply_locked(&patch)?;
    let mut text = doc.source().to_string();
    text.insert(caret.unwrap(), '|');
    Ok(text)
}

const ROW: &str = "#grid(\n  columns: (1fr, 1fr),\n  gutter: 1em,\n  [#figure(\n    image(\"a.png\", alt: \"Low\"),\n    caption: [Low *water*],\n  ) <low>],\n  [#figure(\n    image(\"b.png\"),\n    caption: [High],\n  )],\n)\n\nThe end.\n";

#[test]
fn a_row_shares_one_caption_and_has_its_own_again() {
    let shared = one(ROW, true).unwrap();
    assert_eq!(
        shared,
        "#figure(\n  grid(\n    columns: (1fr, 1fr),\n    gutter: 1em,\n    [#image(\"a.png\", alt: \"Low\")],\n    [#image(\"b.png\")],\n  ),\n  caption: [(a) Low *water*, (b) High|],\n) <low>\n\nThe end.\n"
    );
    let back = one(&shared.replace('|', ""), false).unwrap();
    assert!(back.contains("[Low *water*|]"), "{back}");
    assert_eq!(back.replace('|', ""), ROW);
}

#[test]
fn a_caption_with_no_letters_goes_to_the_first() {
    let shared = "#figure(\n  grid(columns: 2, image(\"a.png\"), image(\"b.png\")),\n  caption: [A day: (a) Dawn, (b) Dusk],\n)\n";
    assert_eq!(
        one(shared, false).unwrap(),
        "#grid(\n  columns: 2,\n  [#figure(\n    image(\"a.png\"),\n    caption: [A day: (a) Dawn, (b) Dusk|],\n  )],\n  [#image(\"b.png\")],\n)\n"
    );
    // One caption among them is the caption of all.
    let one_of = ROW.replace("[High]", "[]");
    assert!(
        one(&one_of, true)
            .unwrap()
            .contains("caption: [Low *water*|]")
    );
}

#[test]
fn a_picture_that_something_points_at_keeps_its_number() {
    // One of them can be the name of all.
    let pointed = format!("{}\nSee @high.\n", ROW.replace("  )],", "  ) <high>],"));
    let shared = one(&pointed, true).unwrap();
    assert!(shared.contains(",\n) <high>\n"), "{shared}");
    let both = format!("{pointed}\nAnd @low.\n");
    assert_eq!(one(&both, true), Err(EditError::Referred));
    assert_eq!(one("#image(\"a.png\")\n", true), Err(EditError::WrongKind));
    assert_eq!(one(ROW, false), Err(EditError::WrongKind));
    // The caption of all of them comes off as any other does.
    let shared = one(ROW, true).unwrap().replace('|', "");
    let mut doc = Document::open(shared.as_str(), Config::default());
    let grid = shared.find("grid(").unwrap()..shared.find(",\n  caption").unwrap();
    let patch = doc.take_caption(grid.clone()).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().contains("  ),\n  numbering: none,\n) <low>"));
    let (patch, _) = doc.add_caption(grid).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().contains("  ),\n  caption: [],\n) <low>"));
}
