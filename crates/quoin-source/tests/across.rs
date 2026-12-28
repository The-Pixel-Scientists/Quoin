// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paragraphs set in the middle or to the right (issue #226).

use quoin_source::{Across, BlockKind, Config, Document, EditError};

/// Sets the paragraphs from the one with `|` in it to the one with `last` in
/// it to `side`, and answers the source with `|` where the cursor is then.
fn set(source: &str, last: &str, side: Option<Across>) -> Result<String, EditError> {
    let at = source.find('|').expect("a cursor");
    let source = source.replacen('|', "", 1);
    let mut doc = Document::open(&source, Config::default());
    let block = |at: usize| {
        let there = |b: &quoin_source::Block| b.range.contains(&at) && b.kind != BlockKind::Break;
        doc.blocks().iter().position(there).expect("a block")
    };
    let (first, last) = (block(at), block(source.find(last).expect(last)));
    let (patch, caret) = doc.set_side(first, last, side, at)?;
    let back = doc.apply(&patch)?;
    let mut text = doc.source().to_string();
    doc.apply(&back)?;
    assert_eq!(doc.source(), source);
    text.insert(caret, '|');
    Ok(text)
}

#[test]
fn a_list_and_a_label_keep_their_place() {
    let list = "- Before\n\n#align(center)[\n  - One\n    - Un|der\n  - Two\n]\n\nAfter.\n";
    assert_eq!(
        set(list, "One", None).unwrap(),
        "- Before\n\n- One\n  - Un|der\n- Two\n\nAfter.\n"
    );
    assert_eq!(
        set(list, "One", Some(Across::Right)).unwrap(),
        "- Before\n\n#align(right)[\n- One\n  - Un|der\n- Two\n]\n\nAfter.\n"
    );
    let named = "#align(center)[Wo|rds] <note>\n\nMore.\n";
    let right = "#align(right)[Wo|rds] <note>\n\nMore.\n";
    assert_eq!(set(named, "ds", Some(Across::Right)).unwrap(), right);
    assert_eq!(set(named, "ds", None).unwrap(), "Wo|rds <note>\n\nMore.\n");
    assert_eq!(
        set(named, "More", Some(Across::Right)).unwrap(),
        "#align(right)[Wo|rds <note>\n\nMore.]\n"
    );
    // With other words after the call it is no more than words.
    assert_eq!(
        set("#align(center)[Wo|rds] and\n", "and", None).unwrap(),
        "#align(center)[Wo|rds] and\n"
    );
}

#[test]
fn a_paragraph_goes_to_the_middle_the_right_and_back() {
    let plain = "One.\n\nTo |my *cat*.\n\nThree.\n";
    let centred = "One.\n\n#align(center)[To |my *cat*.]\n\nThree.\n";
    let right = "One.\n\n#align(right)[To |my *cat*.]\n\nThree.\n";
    assert_eq!(set(plain, "To", Some(Across::Centre)).unwrap(), centred);
    assert_eq!(set(centred, "To", Some(Across::Right)).unwrap(), right);
    // To the left, in a document that runs from the right.
    let left = right.replace("right", "left");
    assert_eq!(set(plain, "To", Some(Across::Left)).unwrap(), left);
    assert_eq!(set(&left, "To", None).unwrap(), plain);
    assert_eq!(set(right, "To", None).unwrap(), plain);
    assert_eq!(set(plain, "To", None).unwrap(), plain);
    // Written another way, and with a semicolon of its own.
    let other = "#align( center, [ To |her ]);\n";
    assert_eq!(set(other, "her", None).unwrap(), "To |her\n");
}

#[test]
fn several_paragraphs_go_together() {
    let plain = "O|ne.\n\nTwo.\n\nThree.\n";
    let both = "#align(center)[O|ne.\n\nTwo.]\n\nThree.\n";
    assert_eq!(set(plain, "Two", Some(Across::Centre)).unwrap(), both);
    assert_eq!(set(both, "Two", None).unwrap(), plain);
    // One that is there already does not end up in another.
    let mixed = "O|ne.\n\n#align(right)[Two.]\n\nThree.\n";
    assert_eq!(set(mixed, "Two", Some(Across::Centre)).unwrap(), both);
}

#[test]
fn only_paragraphs_do() {
    for text in [
        "= Hea|ding\n",
        "- It|em\n",
        "#quote(block: true)[Wo|rds]\n",
        "#pagebreak(|)\n",
    ] {
        let last = &text[..3];
        assert_eq!(
            set(text, last, Some(Across::Centre)),
            Err(EditError::WrongKind),
            "{text}"
        );
    }
}

#[test]
fn one_starts_on_an_empty_line() {
    let doc = Document::open("One.\n\n\n", Config::default());
    let (patch, caret) = doc.start_side(6, Across::Right).unwrap();
    let mut doc = doc;
    doc.apply(&patch).unwrap();
    assert_eq!(&doc.source()[..caret], "One.\n\n#align(right)[");
    assert!(doc.source()[caret..].starts_with(']'));
}

/// `source`, whose `|` is the cursor, once `edit` has changed the block there.
fn done(
    source: &str,
    edit: impl Fn(&Document, usize) -> Result<(quoin_source::Patch, usize), EditError>,
) -> String {
    let at = source.find('|').expect("a cursor");
    let mut doc = Document::open(source.replacen('|', "", 1), Config::default());
    let block = doc.blocks().iter().position(|b| b.range.contains(&at));
    let (patch, caret) = edit(&doc, block.unwrap()).unwrap();
    doc.apply(&patch).unwrap();
    let mut text = doc.source().to_string();
    text.insert(caret, '|');
    text
}

#[test]
fn return_goes_on_in_the_middle() {
    let next = |source: &str| done(source, |d, block| d.go_on_side(block));
    assert_eq!(
        next("#align(center)[One.|]\n\nTwo.\n"),
        "#align(center)[One.]\n\n#align(center)[|]\n\nTwo.\n"
    );
    assert_eq!(
        next("#align(right)[\n  One.\n\n  Two.|\n] <a>"),
        "#align(right)[\n  One.\n\n  Two.\n] <a>\n\n#align(right)[|]\n"
    );
    // An empty line is there already.
    assert_eq!(
        next("#align(center)[One.|]\n\n\n\nTwo.\n"),
        "#align(center)[One.]\n\n#align(center)[|]\n\nTwo.\n"
    );
}

#[test]
fn words_in_the_middle_can_be_a_heading() {
    let kind = |source: &str, kind: BlockKind| {
        let at = source.find('|').unwrap();
        let made = |d: &Document, b| {
            let patch = d.set_block_kind(b, kind.clone())?;
            let caret = d.caret_in_kind(b, Some(&kind), &patch, at).unwrap();
            Ok((patch, caret))
        };
        done(source, made)
    };
    let heading = BlockKind::Heading(2);
    assert_eq!(
        kind("#align(center)[Pro|gramme] <p>\n\nMore.\n", heading.clone()),
        "== Pro|gramme <p>\n\nMore.\n"
    );
    assert_eq!(
        kind("#align(right)[\n  O|ne\n  line\n]\n", heading),
        "== O|ne line\n"
    );
    assert_eq!(
        kind("#align(center)[Te|a]\n", BlockKind::ListItem),
        "- Te|a\n"
    );
    // Two paragraphs are no heading.
    let two = Document::open("#align(center)[One\n\nTwo]\n", Config::default());
    assert!(two.set_block_kind(0, BlockKind::Heading(1)).is_err());
}

#[test]
fn all_that_is_selected_goes_at_once() {
    let sides = |source: &str, side| {
        let mut doc = Document::open(source, Config::default());
        let last = doc.blocks().len() - 1;
        let at = source.find("end").unwrap_or(0);
        let (patch, caret) = doc.set_sides(0, last, side, at)?;
        let back = doc.apply_locked(&patch)?;
        let mut text = doc.source().to_string();
        doc.apply_locked(&back)?;
        assert_eq!(doc.source(), source);
        text.insert(caret, '|');
        Ok::<_, EditError>(text)
    };
    // The title and the headings by their rules, the paragraphs beside one
    // another in one call, and the list where it is.
    let plain = "#title[Awards]\n\n= First\n\nOne.\n\nTwo.\n\n- An item\n\n= Second\n\n== Under\n\nThe end.\n";
    let centred = "#show title: set align(center)\n\n#show heading.where(level: 2): set align(center)\n\n#show heading.where(level: 1): set align(center)\n\n#title[Awards]\n\n= First\n\n#align(center)[One.\n\nTwo.]\n\n- An item\n\n= Second\n\n== Under\n\n#align(center)[The |end.]\n";
    assert_eq!(sides(plain, Some(Across::Centre)).unwrap(), centred);
    let there = centred.replace('|', "");
    let right = centred.replace("(center)", "(right)");
    assert_eq!(sides(&there, Some(Across::Right)).unwrap(), right);
    let back = sides(&there, None).unwrap().replace('|', "");
    assert_eq!(back.trim_start(), plain);
    // Nothing there goes anywhere.
    assert!(sides("- One\n- The end\n", Some(Across::Centre)).is_err());
}
