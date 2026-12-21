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
