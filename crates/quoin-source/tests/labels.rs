//! Labels: what each names, and giving a block a name.

use quoin_source::{Config, Document, EditError};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn block_of(doc: &Document, needle: &str) -> usize {
    let at = doc.source().find(needle).unwrap();
    doc.blocks()
        .iter()
        .position(|b| b.range.start <= at && at < b.range.end)
        .unwrap()
}

#[test]
fn targets_say_what_each_label_names() {
    let doc = open(
        "= Getting *started* <intro>\n\n\
         #figure(image(\"cat.png\"), caption: [A cat, asleep]) <fig:cat>\n\n\
         #figure(table(columns: 2)[a][b], caption: [Sums]) <tab:sums>\n\n\
         $ x^2 $ <eq:square>\n\n\
         See @intro.\n",
    );
    let t: Vec<_> = doc
        .targets()
        .into_iter()
        .map(|t| (t.name, t.kind, t.text))
        .collect();
    assert_eq!(
        t,
        [
            ("intro".into(), "heading", "Getting started".into()),
            ("fig:cat".into(), "figure", "A cat, asleep".into()),
            ("tab:sums".into(), "table", "Sums".into()),
            ("eq:square".into(), "equation", "$ x^2 $".into()),
        ]
    );
}

#[test]
fn headings_figures_and_equations_take_a_name() {
    let cases = [
        ("= Method\n", "Method", "= Method <method>\n"),
        (
            "#figure(image(\"a.png\"))\n",
            "figure",
            "#figure(image(\"a.png\")) <method>\n",
        ),
        ("$ a + b $\n", "a + b", "$ a + b $ <method>\n"),
    ];
    for (source, needle, want) in cases {
        let mut doc = open(source);
        let block = block_of(&doc, needle);
        let patch = doc.add_label(block, None, "method").unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), want);
        assert_eq!(doc.targets().len(), 1);
    }
}

#[test]
fn names_are_checked() {
    let doc = open("= One <one>\n\n= Two\n\nJust words.\n");
    let two = block_of(&doc, "Two");
    assert_eq!(doc.add_label(two, None, "one"), Err(EditError::NameTaken));
    assert_eq!(
        doc.add_label(two, None, "has space"),
        Err(EditError::BadName)
    );
    assert_eq!(doc.add_label(two, None, "1st"), Err(EditError::BadName));
    assert_eq!(doc.add_label(two, None, "sec:"), Err(EditError::BadName));
    let one = block_of(&doc, "One");
    assert_eq!(doc.add_label(one, None, "first"), Err(EditError::NameTaken));
    let words = block_of(&doc, "Just");
    assert_eq!(
        doc.add_label(words, None, "words"),
        Err(EditError::WrongKind)
    );
    assert!(doc.add_label(two, None, "sec:two").is_ok());
}

#[test]
fn a_heading_keeps_its_label_in_its_block() {
    let mut doc = open("= Method <method>\n\nText.\n");
    let first = &doc.blocks()[0];
    assert_eq!(first.range, 0.."= Method <method>".len());
    // Typing at the end of the heading's words keeps the label after them.
    let at = "= Method".len();
    let patch = doc.insert_text(at, " used").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "= Method used <method>\n\nText.\n");
    assert_eq!(doc.targets()[0].text, "Method used");
    assert_eq!(doc.blocks().len(), 3);
}

#[test]
fn a_reference_written_as_a_call_names_nothing() {
    let doc = open(
        "= One <one>\n\nSee@one#ref(<two>) and #cite(<ada>, supplement: [p. 4]), #link(<one>)[there].\n\n#show <one>: strong\n",
    );
    assert_eq!(doc.labels(), ["one"]);
    let names: Vec<_> = doc.targets().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["one"]);
}

#[test]
fn what_has_no_name_yet_can_be_pointed_at() {
    let doc = open(
        "= One <one>\n\n= Two *bold*\n\n= \n\nSee $x$ and $ y $ here.\n\n#figure(image(\"a.png\"), caption: [A _dot_])\n\n#figure(image(\"b.png\")) <b>\n\n#figure(\n  table(columns: 1, [a]),\n  caption: [Counts],\n)\n\n#table(columns: 1, [a])\n\n$ a + b $\n\n#math.equation(block: true, alt: \"x\", $ x $)\n\n#math.equation(alt: \"x\", $x$)\n",
    );
    let found = doc.nameless();
    let shown: Vec<_> = found.iter().map(|n| (n.kind, n.text.as_str())).collect();
    assert_eq!(
        shown,
        [
            ("heading", "Two bold"),
            ("equation", "$ y $"),
            ("figure", "A dot"),
            ("table", "Counts"),
            ("equation", "$ a + b $"),
            ("equation", "$ x $"),
        ]
    );
    // Each can take a name, and is found by it.
    for (i, n) in found.iter().enumerate() {
        let mut doc = doc.clone();
        doc.apply(&doc.add_label(n.block, n.at, "it").unwrap())
            .unwrap();
        let named = doc.targets().into_iter().find(|t| t.name == "it").unwrap();
        assert_eq!((named.kind, named.text), (n.kind, n.text.clone()), "{i}");
        assert_eq!(doc.nameless().len(), found.len() - 1);
    }
}

#[test]
fn each_picture_in_a_row_has_a_name_of_its_own() {
    let doc = open(
        "#grid(\n  columns: (1fr, 1fr),\n  [#figure(image(\"a.png\"), caption: [A])],\n  [#figure(image(\"b.png\"), caption: [B]) <b>],\n)\n",
    );
    let targets = doc.targets();
    assert_eq!((targets[0].kind, &targets[0].text[..]), ("figure", "B"));
    let found = doc.nameless();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].kind, &found[0].text[..]), ("figure", "A"));
    assert_eq!(found[0].nth, Some(0));
    let named = |at| doc.add_label(0, at, "a");
    let patch = named(found[0].at).unwrap();
    let mut made = doc.clone();
    made.apply(&patch).unwrap();
    assert!(made.source().contains("caption: [A]) <a>],"));
    let b = doc.source().find("figure(image(\"b").unwrap();
    assert_eq!(named(Some(b)), Err(EditError::NameTaken));
}

#[test]
fn headings_figures_and_equations_are_counted_wherever_they_are() {
    let text = "= One <a>\n#figure(table[= Two])\n- #figure(rect(), caption: [#figure[x]])\n\
                #let f = figure(rect())\n#box[\n== Three\n]\nfigure(no)\n\
                $x$ or $ y $ and\n#math.equation(block: true, alt: \"z\", $ z $)\n#math.equation($w$)\n";
    let doc = Document::open(text, Default::default());
    let counted = doc.counted();
    let words = |at: &Vec<usize>| -> Vec<String> {
        at.iter()
            .map(|&at| text[at..].chars().take(9).collect())
            .collect()
    };
    assert_eq!(
        words(&counted.headings),
        ["= One <a>", "= Two])\n-", "== Three\n"]
    );
    assert_eq!(
        words(&counted.figures),
        ["figure(ta", "figure(re", "figure[x]", "figure(re"]
    );
    assert_eq!(words(&counted.equations), ["$ y $ and", "math.equa"]);
}
