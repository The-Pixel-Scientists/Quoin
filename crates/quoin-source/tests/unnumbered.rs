// SPDX-License-Identifier: AGPL-3.0-or-later
//! Headings with no number among those that have one (issue #387).

use quoin_source::{BlockKind, Config, Document, unnumbered_rule};

fn open(source: &str) -> Document {
    Document::open(source.to_string(), Config::default())
}

/// The block that starts with `words`, after its sign.
fn block(doc: &Document, words: &str) -> usize {
    let at = doc.source().find(words).unwrap();
    let mut blocks = doc.blocks().iter();
    blocks.position(|b| b.range.contains(&at)).unwrap()
}

fn numbered(doc: &mut Document, words: &str, on: bool) {
    let patch = doc.set_numbered(block(doc, words), on).unwrap();
    doc.apply(&patch).unwrap();
}

const TEXT: &str =
    "#set heading(numbering: \"1.\")\n\n= One\n\nWords.\n\n= Thanks\n\n== Notes <n>\n";

#[test]
fn a_number_goes_and_comes_back() {
    let mut doc = open(TEXT);
    numbered(&mut doc, "Thanks", false);
    let rule = unnumbered_rule("unnumbered");
    assert_eq!(
        doc.source(),
        format!(
            "#set heading(numbering: \"1.\")\n{rule}\n= One\n\nWords.\n\n= Thanks <unnumbered>\n\n== Notes <n>\n"
        )
    );
    numbered(&mut doc, "One", false);
    assert_eq!(doc.source().matches(rule.trim()).count(), 1);
    numbered(&mut doc, "Thanks", true);
    assert!(doc.source().contains(rule.trim()));
    numbered(&mut doc, "One", true);
    assert_eq!(doc.source(), TEXT);
    // One that something points to keeps its name.
    numbered(&mut doc, "Notes", false);
    assert!(doc.source().contains(&unnumbered_rule("n")));
    // What a reference to it says then stays.
    let plain = doc.ready_references("heading");
    assert!(plain.is_none() && doc.source().contains("#show ref: "));
    assert!(doc.source().ends_with("== Notes <n>\n"));
    numbered(&mut doc, "Notes", true);
    assert!(!doc.source().contains("#show <"));
    let one = block(&doc, "Words");
    assert!(doc.set_numbered(one, false).is_err());
}

#[test]
fn it_is_written_in_like_any_other() {
    let mut doc = open(TEXT);
    numbered(&mut doc, "Thanks", false);
    let n = block(&doc, "Thanks");
    let view = &doc.view()[n];
    assert!(view.unnumbered);
    assert_eq!(view.inlines.len(), 1, "{:?}", view.inlines);
    assert_eq!(doc.counts().words, 4);
    let named =
        |doc: &Document| -> Vec<String> { doc.targets().into_iter().map(|t| t.name).collect() };
    assert_eq!(named(&doc), ["n"]);
    let end = doc.source().find("Thanks").unwrap() + "Thanks".len();
    for (typed, after) in [
        (" to", "= Thanks to <unnumbered>"),
        ("!", "= Thanks! <unnumbered>"),
    ] {
        let mut doc = open(doc.source());
        doc.apply(&doc.insert_text(end, typed).unwrap()).unwrap();
        assert!(doc.source().contains(after), "{}", doc.source());
        assert!(doc.view()[n].unnumbered);
    }
    // A space at its end is there to be seen as it is typed.
    let mut spaced = open(doc.source());
    spaced
        .apply(&spaced.insert_text(end, " ").unwrap())
        .unwrap();
    let shown = format!("{:?}", spaced.view()[n].inlines);
    assert!(shown.contains("\"Thanks \""), "{shown}");
    // Enter after it starts a paragraph, and it stays whole.
    let mut split = open(doc.source());
    split.apply(&split.split_block(end).unwrap()).unwrap();
    assert!(
        split.source().contains("= Thanks <unnumbered>\n\n"),
        "{}",
        split.source()
    );
    // It takes a name to be pointed to by.
    let mut pointed = open(doc.source());
    pointed
        .apply(&pointed.add_label(n, None, "thanks").unwrap())
        .unwrap();
    assert!(pointed.source().contains("= Thanks <thanks>"));
    // The rule for that name is one more block above it.
    assert!(pointed.view()[block(&pointed, "Thanks")].unnumbered);
    // Plain words have no number to go without.
    let plain = doc.set_block_kind(n, BlockKind::Paragraph).unwrap();
    doc.apply(&plain).unwrap();
    assert!(doc.source().contains("\n\nThanks\n\n"), "{}", doc.source());
}

#[test]
fn it_stays_without_one_as_its_words_are_cut_and_joined() {
    let rule = unnumbered_rule("unnumbered");
    let text = format!("{rule}\nBefore.\n\n= Thanks to all <unnumbered>\n\nAfter it.\n\n= Last\n");
    let doc = open(&text);
    let at = |words: &str| text.find(words).unwrap();
    let made = |patch: quoin_source::Patch| {
        let mut doc = open(&text);
        doc.apply(&patch).unwrap();
        doc.source()[rule.len() + 1..].to_string()
    };
    let n = block(&doc, "Thanks");
    assert_eq!(
        made(doc.join_with_next(n).unwrap()),
        "Before.\n\n= Thanks to all After it. <unnumbered>\n\n= Last\n"
    );
    assert_eq!(
        made(doc.join_with_next(block(&doc, "Before")).unwrap()),
        "Before. Thanks to all\n\nAfter it.\n\n= Last\n"
    );
    assert_eq!(
        made(doc.delete_range(at(" to all")..at(" it.")).unwrap()),
        "Before.\n\n= Thanks it. <unnumbered>\n\n= Last\n"
    );
    assert_eq!(
        made(doc.delete_range(at("ore.")..at(" to all")).unwrap()),
        "Bef to all\n\nAfter it.\n\n= Last\n"
    );
    assert_eq!(
        made(doc.split_block(at(" to all")).unwrap()),
        "Before.\n\n= Thanks <unnumbered>\n\n= to all <unnumbered>\n\nAfter it.\n\n= Last\n"
    );
}

#[test]
fn a_heading_written_as_a_call_can_be_written_with_signs() {
    let rule = unnumbered_rule("unnumbered");
    let signed = |source: &str| {
        let mut doc = open(source);
        let at = source.find("#heading").unwrap();
        let said = doc.view()[block(&doc, "#heading")].called_heading;
        let made = doc.sign_heading(at);
        assert_eq!(made.is_ok(), said, "{source}");
        let (patch, end) = made.ok()?;
        doc.apply_locked(&patch).unwrap();
        assert!(doc.source()[..end].ends_with("others"), "{source}");
        Some(doc.source().to_string())
    };
    assert_eq!(
        signed("Words.\n\n#heading(level: 2, numbering: none)[Works _of_\nothers]\n\nMore.\n"),
        Some(format!(
            "{rule}\nWords.\n\n== Works _of_ others <unnumbered>\n\nMore.\n"
        ))
    );
    assert_eq!(
        signed("#heading[Works of others] <works>\n").as_deref(),
        Some("= Works of others <works>\n")
    );
    let named = signed("#heading(numbering: none)[Works of others] <works>\n").unwrap();
    assert!(named.contains(&unnumbered_rule("works")));
    // What signs have no way to say, or what has words beside it, stays.
    for left in [
        "#heading(outlined: false)[Works of others]\n",
        "#heading(level: 9)[Works of others]\n",
        "#heading(numbering: \"1\")[Works of others]\n",
        "#heading[Works of others] and more\n",
        "#heading[ ]\n",
    ] {
        assert_eq!(signed(left), None, "{left}");
    }
}

#[test]
fn a_label_right_against_a_heading_is_part_of_it() {
    let mut doc = open("= One<one>\n\nWords.\n");
    assert_eq!(doc.blocks()[0].range, 0..10);
    assert_eq!(doc.blocks()[2].kind, BlockKind::Paragraph);
    numbered(&mut doc, "One", false);
    let source = doc.source().to_string();
    assert!(source.starts_with(&unnumbered_rule("one")), "{source}");
    assert!(source.ends_with("= One<one>\n\nWords.\n"), "{source}");
}

#[test]
fn nothing_goes_in_between_a_heading_and_its_label() {
    for source in ["= One <one>\n\nWords.\n", "= One<one>\n\nWords.\n"] {
        let named = source.split_once("\n\n").unwrap().0;
        let at = "= One".len();
        let doc = open(source);
        for patch in [
            doc.insert_line(at, false).unwrap().0,
            doc.paste_text(at, "- a\n- b").unwrap(),
            doc.split_block(at).unwrap(),
        ] {
            let mut doc = open(source);
            doc.apply(&patch).unwrap();
            assert!(
                doc.source().starts_with(&format!("{named}\n")),
                "{}",
                doc.source()
            );
        }
    }
    // The same for the label of what was a heading.
    let mut doc = open("- One <one>\n");
    let patch = doc.split_block("- One".len()).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- One <one>\n- \n");
}

#[test]
fn an_empty_heading_without_a_number_can_become_an_item() {
    // Its sign and its label share a space (#433).
    let mut doc =
        open("#show <unnumbered>: set heading(numbering: none)\n\n=  <unnumbered>\n\nWords.\n");
    let heading = doc
        .blocks()
        .iter()
        .position(|b| matches!(b.kind, BlockKind::Heading(_)));
    let patch = doc
        .set_block_kind(heading.unwrap(), BlockKind::ListItem)
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source().matches("unnumbered").count(),
        1,
        "{}",
        doc.source()
    );
    assert!(doc.source().ends_with("\n\nWords.\n"), "{}", doc.source());
}
