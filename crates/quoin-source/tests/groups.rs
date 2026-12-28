// SPDX-License-Identifier: AGPL-3.0-or-later
//! One box round several blocks (issue #454).

use quoin_source::{
    BlockKind, COLUMNS, Config, Document, EVEN_COLUMNS, EditError, Place, TOGETHER, TOGETHER_FITS,
};

const DOC: &str = "\
= Trip

Bring these.

#boxed[

== What you need

A *map* and:

- Boots
- A coat

]

After it.
";

fn config() -> Config {
    let mut config = Config::default();
    for name in ["boxed", "aside"] {
        config.paragraph_styles.push(name.into());
        config.template_functions.push(name.into());
    }
    config
}

fn open(source: &str) -> Document {
    Document::open(source.to_string(), config())
}

/// The words each block that is no empty line starts with.
fn blocks(doc: &Document) -> Vec<&str> {
    let all = doc.blocks().iter().filter(|b| b.kind != BlockKind::Break);
    all.map(|b| doc.source()[b.range.clone()].trim()).collect()
}

fn block(doc: &Document, words: &str) -> usize {
    let mut all = doc.blocks().iter();
    all.position(|b| doc.source()[b.range.clone()].contains(words))
        .unwrap()
}

/// `source` without its `|`s, and where they were.
fn marked(source: &str) -> (Document, Vec<usize>) {
    let at = source
        .match_indices('|')
        .enumerate()
        .map(|(n, (i, _))| i - n);
    (open(&source.replace('|', "")), at.collect())
}

#[test]
fn what_is_in_a_box_is_blocks_like_the_others() {
    let doc = open(DOC);
    assert_eq!(
        blocks(&doc),
        [
            "= Trip",
            "Bring these.",
            "#boxed[",
            "== What you need",
            "A *map* and:",
            "- Boots",
            "- A coat",
            "]",
            "After it."
        ]
    );
    assert_eq!(doc.to_source(), DOC);
    let view = doc.view();
    let ends: Vec<_> = view
        .iter()
        .filter_map(|b| Some((b.style.as_deref()?, b.box_starts?)))
        .collect();
    assert_eq!(ends, [("boxed", true), ("boxed", false)]);
    let words = view.iter().find(|b| b.index == block(&doc, "A *map*"));
    assert_eq!(words.unwrap().inlines.len(), 3);
}

#[test]
fn only_a_style_with_its_brackets_on_lines_of_their_own_is_a_box() {
    for source in [
        "#boxed[One.]\n",
        "#boxed[One.\n\nTwo.]\n",
        "#other[\n\nOne.\n\n]\n",
        "Words #boxed[\n\nOne.\n\n]\n",
        "#boxed[\n\nOne.\n\n] words\n",
    ] {
        assert!(
            open(source).view().iter().all(|b| b.box_starts.is_none()),
            "{source}"
        );
    }
}

#[test]
fn words_are_written_in_a_box_as_anywhere_else() {
    let mut doc = open(DOC);
    let at = DOC.find("oots").unwrap() + 4;
    doc.apply(&doc.insert_text(at, " and socks").unwrap())
        .unwrap();
    doc.apply(&doc.split_block(at + 10).unwrap()).unwrap();
    assert!(
        doc.source()
            .contains("- Boots and socks\n- \n- A coat\n\n]")
    );
    // A paragraph with a style of its own in one.
    let mut doc = open("#boxed[\n\nOne.\n\nTwo.\n\n]\n");
    let patch = doc
        .set_paragraph_style(block(&doc, "Two"), Some("aside"))
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "#boxed[\n\nOne.\n\n#aside[Two.]\n\n]\n");
    assert_eq!(
        doc.paragraph_style(block(&doc, "Two")).as_deref(),
        Some("aside")
    );
}

#[test]
fn neither_end_of_a_box_goes_without_the_other() {
    // From the words above it to words in it, and from those to below it.
    for (source, want) in [
        (
            "Ab|ove.\n\n#boxed[\n\nOn|e.\n\nTwo.\n\n]\n\nBelow.\n",
            "Ab\n\n#boxed[\n\ne.\n\nTwo.\n\n]\n\nBelow.\n",
        ),
        (
            "Above.\n\n#boxed[\n\nOne.\n\nT|wo.\n\n]\n\nBe|low.\n",
            "Above.\n\n#boxed[\n\nOne.\n\nT\n\n]\n\nlow.\n",
        ),
        (
            "#boxed[\n\nO|ne.\n\n]\n\n#aside[\n\nT|wo.\n\n]\n",
            "#boxed[\n\nO\n\n]\n\n#aside[\n\nwo.\n\n]\n",
        ),
        ("Ab|ove.\n\n#boxed[\n\nOne.\n\n]\n\nBe|low.\n", "Ablow.\n"),
    ] {
        let (mut doc, at) = marked(source);
        let patch = doc.delete_range(at[0]..at[1]).unwrap();
        doc.apply_locked(&patch).unwrap();
        assert_eq!(doc.source(), want, "{source}");
    }
    let mut doc = open(DOC);
    let end = DOC.find("\n]").unwrap() + 1;
    let patch = doc.replace_locked(end..end + 1, "").unwrap();
    assert!(doc.apply_locked(&patch).is_err());
}

#[test]
fn a_box_goes_round_the_blocks_chosen_and_comes_off_again() {
    let plain = "= Trip\n\nBring:\n\n- Boots\n  - Two\n- A coat\n\nAfter it.\n";
    let mut doc = open(plain);
    let (first, last) = (block(&doc, "Bring"), block(&doc, "A coat"));
    let patch = doc.set_box(first, last, Some("boxed")).unwrap();
    doc.apply_locked(&patch).unwrap();
    let boxed = "= Trip\n\n#boxed[\n\nBring:\n\n- Boots\n  - Two\n- A coat\n\n]\n\nAfter it.\n";
    assert_eq!(doc.source(), boxed);
    let mut other = doc.clone();
    let i = block(&other, "#boxed");
    let patch = other.set_box(i, i, Some("aside")).unwrap();
    other.apply_locked(&patch).unwrap();
    assert_eq!(other.source(), boxed.replace("boxed", "aside"));
    // From an end of it, or anywhere in it.
    for from in ["#boxed", "Boots"] {
        let mut doc = doc.clone();
        let i = block(&doc, from);
        let patch = doc.set_box(i, i, None).unwrap();
        doc.apply_locked(&patch).unwrap();
        assert_eq!(doc.source(), plain);
    }
    // Nested items go with what they are under.
    let mut doc = open(plain);
    let two = block(&doc, "Two");
    let patch = doc.set_box(two, two, Some("boxed")).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(
        doc.source()
            .contains("Bring:\n\n#boxed[\n\n- Boots\n  - Two\n\n]\n- A coat"),
        "{}",
        doc.source()
    );
}

#[test]
fn a_box_takes_in_paragraphs_that_had_one_each() {
    let mut doc = open("#boxed[One.]\n\n#boxed[Two.]\n\n- Three\n");
    let last = block(&doc, "Three");
    let patch = doc.set_box(0, last, Some("boxed")).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), "#boxed[\n\nOne.\n\nTwo.\n\n- Three\n\n]\n");
}

#[test]
fn what_typst_refuses_in_a_box_stays_out_of_it() {
    let doc = open("One.\n\n#pagebreak()\n\nTwo.\n\n#set text(red)\n\nThree.\n");
    let of = |words| block(&doc, words);
    for (first, last) in [(0, of("Two")), (of("Two"), of("Three"))] {
        assert_eq!(
            doc.set_box(first, last, Some("boxed")),
            Err(EditError::Locked)
        );
    }
}

#[test]
fn blocks_move_into_a_box_and_out_of_it() {
    let mut doc = open("Above.\n\n#boxed[\n\nOne.\n\nTwo.\n\n]\n\nBelow.\n");
    let mut go = |words: &str, up: bool| {
        let i = block(&doc, words);
        let (patch, _) = doc.move_blocks(i, i, up).unwrap();
        doc.apply_locked(&patch).unwrap();
        doc.source().to_string()
    };
    assert_eq!(
        go("Below", true),
        "Above.\n\n#boxed[\n\nOne.\n\nTwo.\n\nBelow.\n\n]\n"
    );
    assert_eq!(
        go("One", true),
        "Above.\n\nOne.\n\n#boxed[\n\nTwo.\n\nBelow.\n\n]\n"
    );
    // Either end moves the whole of it.
    assert_eq!(
        go("#boxed", true),
        "Above.\n\n#boxed[\n\nTwo.\n\nBelow.\n\n]\n\nOne.\n"
    );
    let mut doc = open("#pagebreak()\n\n#boxed[\n\nOne.\n\n]\n\n#aside[\n\nTwo.\n\n]\n");
    let (patch, _) = doc.move_blocks(0, 0, false).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "#boxed[\n\nOne.\n\n]\n\n#pagebreak()\n\n#aside[\n\nTwo.\n\n]\n"
    );
}

#[test]
fn a_section_stays_on_its_side_of_a_box() {
    let source = "= One\n\n#boxed[\n\n= In\n\nWords.\n\n= Out\n\n]\n\n= Two\n\nLast.\n";
    let mut doc = open(source);
    let (patch, _) = doc.move_section(0, Place::Down).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "= Two\n\nLast.\n\n= One\n\n#boxed[\n\n= In\n\nWords.\n\n= Out\n\n]\n"
    );
    let mut doc = open(source);
    let (patch, _) = doc.move_section(block(&doc, "= In"), Place::Down).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "= One\n\n#boxed[\n\n= Out\n\n= In\n\nWords.\n\n]\n\n= Two\n\nLast.\n"
    );
    assert!(doc.move_section(block(&doc, "= In"), Place::Down).is_err());
    let names: Vec<_> = doc
        .sections(&doc.counted())
        .into_iter()
        .map(|s| s.text)
        .collect();
    assert_eq!(names, ["One", "Out", "In", "Two"]);
}

#[test]
fn blocks_kept_on_one_page_are_held_like_a_box() {
    let mut doc = open("= Quay\n\nOne.\n\n- Two\n- Three\n\nFour.\n");
    let (first, last) = (block(&doc, "One."), block(&doc, "Three"));
    let patch = doc.set_box(first, last, Some(TOGETHER)).unwrap();
    doc.apply_locked(&patch).unwrap();
    let kept = "#block(breakable: false)[\n\nOne.\n\n- Two\n- Three\n\n]";
    assert_eq!(doc.source(), format!("= Quay\n\n{kept}\n\nFour.\n"));
    assert_eq!(doc.together(), 1);
    let views = doc.view();
    let ends: Vec<_> = views.iter().filter(|b| b.box_starts.is_some()).collect();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|b| b.style.as_deref() == Some(TOGETHER)));

    // One higher than a page goes on over the next, which the file says once.
    let rule = doc.together_fits().unwrap();
    doc.apply_locked(&rule).unwrap();
    assert!(doc.source().starts_with(TOGETHER_FITS), "{}", doc.source());
    assert!(doc.together_fits().is_none());

    // A box goes inside it, and it comes off alone.
    let at = block(&doc, "One.");
    let patch = doc.set_box(at, at + 2, Some("boxed")).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(
        doc.source().contains("false)[\n\n#boxed[\n\nOne."),
        "{}",
        doc.source()
    );
    let patch = doc.set_box(block(&doc, "#block("), 0, None).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(!doc.source().contains("\n#block("));
    assert!(doc.source().contains("#boxed[\n\nOne."));
}

#[test]
fn a_part_of_the_page_goes_in_columns_and_out_again() {
    let mut doc = open("One.\n\n- Two\n- Three\n\nFour.\n");
    let [two, three] = COLUMNS;
    let at = block(&doc, "Two");
    let patch = doc.set_box(at, block(&doc, "Three"), Some(two)).unwrap();
    doc.apply_locked(&patch).unwrap();
    let made = "One.\n\n#columns(2, gutter: 2em)[\n\n- Two\n- Three\n\n]\n\nFour.\n";
    assert_eq!(doc.source(), made);
    let views = doc.view();
    let ends = views.iter().filter(|b| b.box_starts.is_some());
    assert!(ends.map(|b| b.style.as_deref()).eq([Some(two), Some(two)]));

    // Not in columns of their own, nor with others.
    let at = block(&doc, "Two");
    assert_eq!(doc.set_box(at, at, Some(three)), Err(EditError::WrongKind));
    assert_eq!(doc.set_box(0, at, Some(three)), Err(EditError::WrongKind));

    let rule = doc.together_fits().unwrap();
    doc.apply_locked(&rule).unwrap();
    assert!(doc.source().starts_with(EVEN_COLUMNS), "{}", doc.source());
    assert!(doc.together_fits().is_none());

    let patch = doc.set_box(block(&doc, "#columns("), 0, None);
    assert!(patch.is_ok());
    let first = block(&doc, "#columns(");
    let patch = doc.set_box(first, first, Some(three)).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().ends_with(&made.replace("(2", "(3")));
    let patch = doc.set_box(block(&doc, "Two"), 0, None).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().ends_with("One.\n\n- Two\n- Three\n\nFour.\n"));

    // A break to the next column would be one to the next page.
    let mut doc =
        open("#columns(2, gutter: 2em)[\n\nOne.\n\n#colbreak()\n\n#colbreak()\n\nTwo.\n\n]\n");
    let patch = doc.set_box(block(&doc, "Two"), 0, None).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), "One.\n\nTwo.\n");
}

#[test]
fn other_blocks_of_typst_are_left_alone() {
    for call in [
        "block",
        "block(breakable: true)",
        "block(breakable: false, inset: 8pt)",
        "columns(2)",
        "columns(4, gutter: 2em)",
    ] {
        let doc = open(&format!("#{call}[\n\nOne.\n\n]\n"));
        assert_eq!(doc.together(), 0, "{call}");
        assert_eq!(blocks(&doc).len(), 1, "{call}");
    }
}

#[test]
fn the_cursor_goes_into_a_box_from_its_end() {
    let source = "One.\n\n#boxed[\n\n#block(breakable: false)[\n\nTwo.\n\n]\n\n]\n\nThree.\n";
    let doc = open(source);
    let last = source.find("Two.").unwrap() + 4;
    for (at, _) in source.match_indices(']') {
        assert_eq!(doc.into_box(at), last);
        assert_eq!(doc.into_box(at + 1), last);
    }
    for at in [0, 4, last, source.len() - 1] {
        assert_eq!(doc.into_box(at), at);
    }
}
