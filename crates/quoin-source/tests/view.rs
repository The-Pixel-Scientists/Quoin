//! The editor's view of a document.

use quoin_source::{Arg, BlockKind, BlockKindView, Config, Document, Inline, Mark};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn text_runs_carry_marks_and_exact_ranges() {
    let src = "Plain *bold _both_* end";
    let doc = open(src);
    let v = doc.view();
    assert_eq!(v.len(), 1);
    let runs: Vec<(String, Vec<Mark>)> = v[0]
        .inlines
        .iter()
        .map(|i| match i {
            Inline::Text {
                text,
                marks,
                range,
                exact,
            } => {
                if *exact {
                    assert_eq!(&src[range.clone()], text);
                }
                (text.clone(), marks.clone())
            }
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(
        runs,
        [
            ("Plain ".to_string(), vec![]),
            ("bold ".to_string(), vec![Mark::Strong]),
            ("both".to_string(), vec![Mark::Strong, Mark::Emph]),
            (" end".to_string(), vec![]),
        ]
    );
}

#[test]
fn headings_and_list_items_show_their_text_only() {
    let doc = open("== Title here\n\n- item *one*");
    let v = doc.view();
    assert_eq!(v[0].kind, BlockKindView::Heading { level: 2 });
    assert!(matches!(&v[0].inlines[0], Inline::Text { text, .. } if text == "Title here"));
    let item = v
        .iter()
        .find(|b| b.kind == BlockKindView::ListItem)
        .unwrap();
    assert!(matches!(&item.inlines[0], Inline::Text { text, .. } if text == "item "));
}

#[test]
fn footnotes_are_calls_with_editable_content() {
    let src = "Text#footnote[A *note*.] after";
    let v = open(src).view();
    let call = v[0]
        .inlines
        .iter()
        .find(|i| matches!(i, Inline::Call { .. }))
        .unwrap();
    let Inline::Call {
        name, args, range, ..
    } = call
    else {
        unreachable!()
    };
    assert_eq!(name, "footnote");
    assert_eq!(&src[range.clone()], "#footnote[A *note*.]");
    let Arg::Content { inlines, .. } = &args[0] else {
        panic!("{args:?}")
    };
    assert!(matches!(&inlines[0], Inline::Text { text, .. } if text == "A "));
}

#[test]
fn figures_show_locked_arguments_as_chips() {
    let src = "#figure(rect(width: 4cm), caption: [A box.]) <fig>";
    let v = open(src).view();
    let Inline::Call { name, args, .. } = &v[0].inlines[0] else {
        panic!("{:?}", v[0].inlines)
    };
    assert_eq!(name, "figure");
    assert!(matches!(&args[0], Arg::Chip { name: None, .. }));
    assert!(matches!(&args[1], Arg::Content { name: Some(n), .. } if n == "caption"));
    assert!(matches!(v[0].inlines.last(), Some(Inline::Label { name, .. }) if name == "fig"));
}

#[test]
fn locked_blocks_and_inline_chips() {
    let src = "#set page(margin: 1cm)\n\nSee #mystery(1) here.";
    let v = open(src).view();
    assert_eq!(v[0].kind, BlockKindView::Locked);
    assert!(matches!(&v[0].inlines[0], Inline::Chip { label, .. } if label == "set"));
    let p = v
        .iter()
        .find(|b| b.kind == BlockKindView::Paragraph)
        .unwrap();
    assert!(
        p.inlines
            .iter()
            .any(|i| matches!(i, Inline::Chip { label, .. } if label == "mystery"))
    );
}

#[test]
fn escapes_and_shorthands_are_atomic() {
    let v = open("a\\*b -- c").view();
    let atomic: Vec<String> = v[0]
        .inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text {
                text, exact: false, ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(atomic, ["*", "–"]);
}

#[test]
fn maths_and_raw_written_straight_in_as_cells_are_owned() {
    let src = "#table(columns: 2, $x^2$, `code`)\n";
    let doc = Document::open(src, Config::default());
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    assert!(doc.blocks()[0].locked.is_empty());
    let view = doc.view();
    let Inline::Call { args, .. } = &view[0].inlines[0] else {
        panic!("{view:?}");
    };
    assert!(matches!(
        &args[1],
        Arg::Content { inlines, .. } if matches!(inlines[..], [Inline::Math { .. }])
    ));
    assert!(matches!(
        &args[2],
        Arg::Content { inlines, .. } if matches!(inlines[..], [Inline::Raw { .. }])
    ));
}

/// Issue #18: a picture or a table inside a figure is a call of its own,
/// with its arguments, so the editor can show the picture's alt text and
/// the table's cells.
#[test]
fn calls_inside_figures_show_their_arguments() {
    let src = "#figure(image(\"a.png\", alt: \"A dot\"), caption: [A dot])\n\n#figure(table(columns: 2, table.header[Name][Age], [Ann], table.cell(colspan: 2)[Wide]))";
    let v = open(src).view();
    let Inline::Call { args, .. } = &v[0].inlines[0] else {
        panic!("{:?}", v[0].inlines)
    };
    let Arg::Call {
        callee,
        args: image,
        range,
        ..
    } = &args[0]
    else {
        panic!("{args:?}")
    };
    assert_eq!(callee, "image");
    assert_eq!(&src[range.clone()], "image(\"a.png\", alt: \"A dot\")");
    assert!(matches!(&image[0], Arg::Value { name: None, source, .. } if source == "\"a.png\""));
    assert!(
        matches!(&image[1], Arg::Value { name: Some(n), source, .. } if n == "alt" && source == "\"A dot\"")
    );

    let table = v.iter().rev().find_map(|b| match b.inlines.first() {
        Some(Inline::Call { args, .. }) => match &args[0] {
            Arg::Call { callee, args, .. } if callee == "table" => Some(args.clone()),
            _ => None,
        },
        _ => None,
    });
    let table = table.expect("a table");
    let shape: Vec<String> = table
        .iter()
        .map(|a| match a {
            Arg::Value { name, .. } => format!("value {}", name.as_deref().unwrap_or("")),
            Arg::Content { .. } => "cell".into(),
            Arg::Call { callee, args, .. } => format!("{callee} {}", args.len()),
            Arg::Chip { .. } => "chip".into(),
        })
        .collect();
    assert_eq!(
        shape,
        ["value columns", "table.header 2", "cell", "table.cell 2"]
    );
}

/// Issue #18: alt text is written as an escaped string, on a picture inside
/// a figure as on one standing alone.
#[test]
fn alt_text_is_set_as_a_safe_string() {
    let src = "#figure(image(\"a.png\"), caption: [A dot])\n\n#image(\"b.png\", alt: \"old\")";
    let mut doc = open(src);
    let image = src.find("image(").unwrap();
    let call = image..src.find(", caption").unwrap();
    let p = doc
        .set_text_arg(call, "alt", "A \"dot\" \\ and a\nline")
        .unwrap();
    doc.apply(&p).unwrap();
    assert!(
        doc.source().starts_with(
            "#figure(image(\"a.png\", alt: \"A \\\"dot\\\" \\\\ and a\\nline\"), caption"
        ),
        "{}",
        doc.source()
    );
    let start = doc.source().find("#image").unwrap();
    let end = doc.source().len();
    let p = doc.set_text_arg(start..end, "alt", "new").unwrap();
    doc.apply(&p).unwrap();
    assert!(doc.source().ends_with("#image(\"b.png\", alt: \"new\")"));
    assert_eq!(doc.error_count(), 0);
}

/// Issue #121: a new picture or table is a figure holding its call, so it
/// gets the same card as one written by hand.
#[test]
fn new_pictures_and_tables_are_figures() {
    let src = format!(
        "Text.\n\n{}\n\n{}\n",
        quoin_source::picture_markup("assets/a.png", "A dot", "Dot"),
        quoin_source::table_markup(2, 2, true, "").unwrap()
    );
    let v = open(&src).view();
    let callees: Vec<String> = v
        .iter()
        .filter_map(|b| match b.inlines.first() {
            Some(Inline::Call { args, .. }) => match args.first() {
                Some(Arg::Call { callee, .. }) => Some(callee.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(callees, ["image", "table"], "{v:#?}");
}

/// Issues #232 and #233: a line break holds the space after it, and a space
/// typed after bold words at the end of a paragraph is shown there.
#[test]
fn spaces_at_the_end_and_after_a_line_break() {
    let inlines = |src: &str| -> Vec<String> {
        let shown = open(src).view().swap_remove(0).inlines;
        let part = |i: &Inline| match i {
            Inline::Text { text, marks, .. } => format!("{text}{}", marks.len()),
            Inline::Linebreak { range } => format!("break {range:?}"),
            _ => String::new(),
        };
        shown.iter().map(part).collect()
    };
    assert_eq!(inlines("A *b* \n\nC\n"), ["A 0", "b1", " 0"]);
    assert_eq!(inlines("A \\ b"), ["A 0", "break 2..4", "b0"]);
    assert_eq!(inlines("A \\\n  b"), ["A 0", "break 2..6", "b0"]);
    assert_eq!(inlines("A \\ \n\nB"), ["A 0", "break 2..4"]);
    assert_eq!(inlines("A \\ \n"), ["A 0", "break 2..4"]);
}

/// Issue #232.
#[test]
fn a_new_line_in_the_same_paragraph() {
    let broken = |src: &str| {
        let at = src.find('|').unwrap();
        let mut doc = open(&src.replace('|', ""));
        let p = doc.break_line(at)?;
        doc.apply(&p).unwrap();
        assert_eq!(doc.error_count(), 0);
        let mut text = doc.source().to_string();
        text.insert(p.range.start + p.text.len(), '|');
        Ok::<_, quoin_source::EditError>(text)
    };
    for (from, to) in [
        ("Quay Street|Hull\n", "Quay Street \\ |Hull\n"),
        ("Quay Street | Hull\n", "Quay Street \\ |Hull\n"),
        ("Quay Street|\n\nHull\n", "Quay Street \\ |\n\nHull\n"),
        ("One \\ |\n", "One \\ \\ |\n"),
        ("- One|\n- Two\n", "- One \\ |\n- Two\n"),
        ("= One| two\n", "= One \\ |two\n"),
        ("*bo|ld*\n", "*bo \\ |ld*\n"),
        ("#align(right)[A|- b]\n", "#align(right)[A \\ |- b]\n"),
    ] {
        assert_eq!(broken(from).unwrap(), to);
    }
    // An empty paragraph is an empty line already.
    assert_eq!(broken("A\n\n|\n\nB\n").unwrap(), "A\n\n|\n\nB\n");
}

#[test]
fn a_heading_or_item_with_no_words_shows_none() {
    let doc = open("= \n\n- \n\n+ \n\n==  \n");
    let shown: Vec<String> = doc
        .view()
        .iter()
        .filter(|b| b.kind != BlockKindView::Break)
        .map(|b| {
            b.inlines
                .iter()
                .map(|i| match i {
                    Inline::Text { text, .. } => text.as_str(),
                    _ => "?",
                })
                .collect()
        })
        .collect();
    // A second space was typed after the first.
    assert_eq!(shown, ["", "", "", " "]);
}

#[test]
fn maths_with_no_code_but_none_is_owned() {
    let locked = |src: &str| {
        Document::open(src, Config::default())
            .blocks()
            .iter()
            .any(|b| b.kind == BlockKind::Locked || !b.locked.is_empty())
    };
    assert!(!locked("$ mat(delim: #none, a, b; c, d) $\n"));
    assert!(!locked("In $mat(delim: #none, a; b)$ words.\n"));
    for code in ["$ #calc.pi $\n", "$ #none + #x $\n", "$ vec(#1) $\n"] {
        assert!(locked(code), "{code}");
    }
}
