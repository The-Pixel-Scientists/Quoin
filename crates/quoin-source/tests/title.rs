// SPDX-License-Identifier: AGPL-3.0-or-later
//! The title a document starts with (#329).

use quoin_source::{BlockKind, Config, Document, EditError, Patch};

fn open(source: &str) -> Document {
    Document::open(source, Config::default())
}

fn after(source: &str, patch: Patch) -> String {
    let mut doc = open(source);
    let made = doc.apply(&patch);
    assert!(made.is_ok(), "{source:?} {patch:?} {made:?}");
    doc.source().to_string()
}

/// The block that `words` are in.
fn block(doc: &Document, words: &str) -> usize {
    let at = doc.source().find(words).unwrap();
    let found = doc.blocks().iter().position(|b| b.range.contains(&at));
    found.unwrap()
}

#[test]
fn the_cursor_stays_in_the_words_when_they_become_something_else() {
    // `|` is the cursor, before and after. #499.
    let heading = BlockKind::Heading(1);
    let cases = [
        ("#title[Lemon cake|]\n", Some(&heading), "= Lemon cake|\n"),
        ("#title[|Lemon cake]\n", Some(&heading), "= |Lemon cake\n"),
        (
            "= Lemon |cake <a>\n",
            Some(&BlockKind::ListItem),
            "- Lemon |cake <a>\n",
        ),
        ("== Lemon cake|\n", None, "#title[Lemon cake|]\n"),
        (
            "#title[- Lemon| cake]\n",
            Some(&BlockKind::Paragraph),
            "\\- Lemon| cake\n",
        ),
        (
            "Lemon\ncake |and\ntea\n",
            Some(&heading),
            "= Lemon cake |and tea\n",
        ),
        (
            "#align(center)[Lemon c|ake]\n",
            Some(&heading),
            "= Lemon c|ake\n",
        ),
        (
            "One.\n\nLemon cake|\n",
            None,
            "One.\n\n#title[Lemon cake|]\n",
        ),
        (
            "- One\n- Lemon| cake\n",
            Some(&heading),
            "- One\n= Lemon| cake\n",
        ),
    ];
    for (source, kind, made) in cases {
        let at = source.find('|').unwrap();
        let source = source.replace('|', "");
        let doc = open(&source);
        let i = block(&doc, "Lemon");
        let patch = match kind {
            Some(kind) => doc.set_block_kind(i, kind.clone()),
            None => doc.set_title(i),
        };
        let patch = patch.unwrap();
        let now = doc
            .caret_in_kind(i, kind, &patch, at)
            .unwrap_or_else(|| panic!("{source:?} {patch:?}"));
        let mut text = after(&source, patch);
        text.insert(now, '|');
        assert_eq!(text, made);
    }
}

#[test]
fn a_title_is_a_paragraph_of_its_own_style() {
    let doc = open("#title[Annual review]\n\nWords.\n");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    assert_eq!(doc.paragraph_style(0).as_deref(), Some("title"));
    // It is the title that the settings hold, or more than words.
    for other in ["#title()\n", "#title(auto)\n", "#title(\"Tides\")\n"] {
        let doc = open(other);
        assert_eq!(doc.paragraph_style(0), None, "{other}");
        assert!(!doc.blocks()[0].locked.is_empty(), "{other}");
    }
    // A function of the document's own by that name is not it.
    let own = "#let title(body) = strong(body)\n#title[Annual review]\n";
    let doc = open(own);
    assert_eq!(doc.paragraph_style(block(&doc, "Annual")), None);
    assert!(doc.set_title(block(&doc, "Annual")).is_err());
}

#[test]
fn other_kinds_become_the_title_and_back() {
    for (was, title) in [
        ("= A *b*\n\nWords.\n", "#title[A *b*]\n\nWords.\n"),
        ("=== A\nWords.\n", "#title[A]\n\nWords.\n"),
        ("A\nb\n\nWords.\n", "#title[A\nb]\n\nWords.\n"),
        ("- A\n\nWords.\n", "#title[A]\n\nWords.\n"),
        ("= \n\nWords.\n", "#title[]\n\nWords.\n"),
        ("= 1. A\n", "#title[1\\. A]\n"),
    ] {
        let doc = open(was);
        assert_eq!(after(was, doc.set_title(0).unwrap()), title);
        assert_eq!(open(title).set_title(0).unwrap().text, "");
    }
    for (kind, made) in [
        (BlockKind::Paragraph, "A *b*\n\nWords.\n"),
        (BlockKind::Heading(1), "= A *b*\n\nWords.\n"),
        (BlockKind::Heading(2), "== A *b*\n\nWords.\n"),
        (BlockKind::ListItem, "- A *b*\n\nWords.\n"),
    ] {
        let title = "#title[A *b*]\n\nWords.\n";
        assert_eq!(
            after(title, open(title).set_block_kind(0, kind).unwrap()),
            made
        );
    }
    let dated = "#title[1. A]\n";
    let made = after(
        dated,
        open(dated).set_block_kind(0, BlockKind::Paragraph).unwrap(),
    );
    assert_eq!(made, "1\\. A\n");
    let empty = "#title[]\n\nWords.\n";
    let made = after(
        empty,
        open(empty)
            .set_block_kind(0, BlockKind::Heading(1))
            .unwrap(),
    );
    assert_eq!(made, "= \n\nWords.\n");
}

#[test]
fn what_cannot_be_the_title_stays() {
    for (source, why) in [
        ("= A <a>\n\n@a\n", EditError::Referred),
        ("#quote(block: true)[A]\n", EditError::WrongKind),
        ("#align(center)[A]\n", EditError::WrongKind),
        ("#figure(image(\"a.png\"))\n", EditError::WrongKind),
        ("#pagebreak()\n", EditError::WrongKind),
    ] {
        assert_eq!(open(source).set_title(0), Err(why), "{source}");
    }
}

#[test]
fn return_in_the_title_goes_on_in_a_paragraph() {
    for (source, made) in [
        (
            "#title[Annual| review]\n\nWords.\n",
            "#title[Annual]\n\n|review\n\nWords.\n",
        ),
        ("#title[Annual |review]\n", "#title[Annual]\n\n|review\n"),
        (
            "#title[Annual review|]\n\nWords.\n",
            "#title[Annual review]\n\n|\n\nWords.\n",
        ),
        ("#title[Annual review|]\n", "#title[Annual review]\n\n|\n"),
        ("#title[Annual review|]", "#title[Annual review]\n\n|\n"),
        ("#title[|Annual review]\n", "\n\n#title[|Annual review]\n"),
        ("#title[A *b| c*]\n", "#title[A *b*]\n\n|*c*\n"),
        ("#title[|]\n", "#title[]\n\n|\n"),
    ] {
        let at = source.find('|').unwrap();
        let source = source.replace('|', "");
        let (patch, caret) = open(&source).split_title(at).unwrap().unwrap();
        let mut now = after(&source, patch);
        now.insert(caret, '|');
        assert_eq!(now, made);
    }
    assert!(open("Words.\n").split_title(2).is_none());
}

#[test]
fn a_title_starts_on_an_empty_line_and_joins_what_is_beside_it() {
    let source = "\n\nWords.\n";
    let (patch, caret) = open(source).start_title(0).unwrap();
    let made = after(source, patch);
    assert!(made.starts_with("#title[]\n\nWords."), "{made:?}");
    assert_eq!(caret, "#title[".len());

    for (source, made) in [
        ("#title[A]\n\nb *c*\n", "#title[A b *c*]\n"),
        ("#title[A]\n\n== b\n", "#title[A b]\n"),
        ("A\n\n#title[b]\n\nC\n", "A b\n\nC\n"),
    ] {
        let doc = open(source);
        assert_eq!(after(source, doc.join_with_next(0).unwrap()), made);
    }
}
