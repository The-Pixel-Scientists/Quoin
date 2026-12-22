//! Frames placed on the page (#34): each edit touches only its own call.

use std::ops::Range;

use quoin_source::{Config, Document, EditError, Geometry, Layer};

const MM: f64 = 72.0 / 25.4;

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn three() -> Document {
    open(
        "#import \"quoin-frames.typ\": frame\n= Title\n\n#frame(x: 10mm, y: 1cm, width: 40mm, height: 20mm)[A]\n\nWords #sym.arrow and #odd(1).\n\n#frame(x: 20mm, y: 20mm)[B *bold*]\n\n#frame(x: 2 * 15mm)[C]\n",
    )
}

fn text<'a>(doc: &'a Document, r: &Range<usize>) -> &'a str {
    &doc.source()[r.clone()]
}

#[test]
fn frames_are_found_only_through_quoins_own_file() {
    let doc = three();
    let frames = doc.frames();
    assert_eq!(frames.len(), 3);
    assert_eq!(
        text(&doc, &frames[1].range),
        "#frame(x: 20mm, y: 20mm)[B *bold*]"
    );
    // A place worked out by code is shown but not dragged.
    let movable: Vec<bool> = frames.iter().map(|f| f.movable).collect();
    assert_eq!(movable, [true, true, false]);

    assert!(open("#let frame(b) = b\n#frame[x]\n").frames().is_empty());
    let renamed = open("#import \"/quoin-frames.typ\": frame as at\n#at(x: 1mm)[x]\n");
    assert_eq!(renamed.frames().len(), 1);
    // One call in a loop draws many frames, so none of them can be dragged.
    let looped =
        open("#import \"quoin-frames.typ\": frame\n#for i in (1, 2) [#frame(x: 1mm)[x]]\n");
    assert!(!looped.frames()[0].movable);
}

#[test]
fn moving_a_frame_changes_only_what_moved() {
    let mut doc = three();
    let before = doc.source().to_string();
    let call = doc.frames()[0].range.clone();
    let patch = doc
        .set_frame(
            call.clone(),
            Geometry {
                x: Some(12.5 * MM),
                y: Some(10.0 * MM),
                ..Default::default()
            },
        )
        .unwrap();
    // `y` is where it was, so only `x` changes.
    assert_eq!(patch.text, "2.5");
    let undo = doc.apply(&patch).unwrap();
    assert_eq!(
        text(&doc, &doc.frames()[0].range),
        "#frame(x: 12.5mm, y: 1cm, width: 40mm, height: 20mm)[A]"
    );
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), before);

    // Centimetres stay centimetres, and a turn is added when there is one.
    let patch = doc
        .set_frame(
            call,
            Geometry {
                y: Some(-25.0 * MM),
                rotate: Some(-7.5),
                ..Default::default()
            },
        )
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        text(&doc, &doc.frames()[0].range),
        "#frame(x: 10mm, y: -2.5cm, width: 40mm, height: 20mm, rotate: -7.5deg)[A]"
    );
}

#[test]
fn a_frame_set_by_code_or_with_no_size_is_refused() {
    let doc = three();
    let frames = doc.frames();
    let moved = Geometry {
        x: Some(1.0),
        ..Default::default()
    };
    assert_eq!(
        doc.set_frame(frames[2].range.clone(), moved),
        Err(EditError::Locked)
    );
    assert_eq!(doc.set_frame(0..5, moved), Err(EditError::WrongKind));
    let flat = Geometry {
        height: Some(0.0),
        ..Default::default()
    };
    assert_eq!(
        doc.set_frame(frames[0].range.clone(), flat),
        Err(EditError::OutOfBounds)
    );
}

#[test]
fn a_new_frame_brings_its_import_once() {
    let at = Geometry {
        x: Some(20.0 * MM),
        y: Some(30.0 * MM),
        width: Some(60.0 * MM),
        height: Some(40.0 * MM),
        rotate: Some(0.0),
    };
    let mut doc = open("#set page(paper: \"a4\")\n\nFirst.\n\nSecond.\n");
    let first = doc
        .blocks()
        .iter()
        .position(|b| doc.source()[b.range.clone()].starts_with("First"));
    let (patch, call) = doc.insert_frame(first, at, "quoin-frames.typ").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "#import \"quoin-frames.typ\": frame\n#set page(paper: \"a4\")\n\nFirst.\n\n#frame(x: 20mm, y: 30mm, width: 60mm, height: 40mm)[]\n\nSecond.\n"
    );
    assert_eq!(doc.frames()[0].range, call);
    assert!(doc.frames()[0].movable);

    let last = doc.blocks().len() - 1;
    let (patch, call) = doc
        .insert_frame(Some(last), at, "quoin-frames.typ")
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source().matches("#import").count(), 1);
    assert_eq!(doc.frames()[1].range, call);

    // A document with a `frame` of its own keeps it.
    let mut doc = open("#let frame(b) = b\n#frame[x]");
    let (patch, call) = doc.insert_frame(Some(1), at, "/quoin-frames.typ").unwrap();
    doc.apply(&patch).unwrap();
    assert!(
        doc.source()
            .starts_with("#import \"/quoin-frames.typ\": frame as quoin-frame\n#let")
    );
    assert_eq!(text(&doc, &call).split('(').next(), Some("#quoin-frame"));
    assert_eq!(doc.frames().len(), 1);
}

#[test]
fn layers_swap_calls_and_leave_the_text_between() {
    let mut doc = three();
    let all: Vec<_> = doc.frames().into_iter().map(|f| f.range).collect();
    let page = &all[..2];
    let before = doc.source().to_string();
    let (patch, at) = doc
        .layer_frame(all[0].clone(), page, Layer::Forward)
        .unwrap();
    let undo = doc.apply(&patch).unwrap();
    assert!(text(&doc, &at).ends_with("[A]"));
    let source = doc.source();
    assert!(source.contains("= Title\n\n#frame(x: 20mm, y: 20mm)[B *bold*]\n\nWords #sym.arrow and #odd(1).\n\n#frame(x: 10mm"));
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), before);
    assert_eq!(
        doc.layer_frame(all[0].clone(), page, Layer::Back),
        Err(EditError::NoNeighbour)
    );

    let doc = open(
        "#import \"quoin-frames.typ\": frame\n#frame(x: 1mm)[A]\n\n#frame(x: 2mm)[B]\n\n#frame(x: 3mm)[C]\n",
    );
    let all: Vec<_> = doc.frames().into_iter().map(|f| f.range).collect();
    for (to, want) in [(Layer::Front, "BCA"), (Layer::Forward, "BAC")] {
        let mut doc = doc.clone();
        let (patch, at) = doc.layer_frame(all[0].clone(), &all, to).unwrap();
        doc.apply(&patch).unwrap();
        let order: String = doc
            .frames()
            .iter()
            .map(|f| text(&doc, &f.range).chars().rev().nth(1).unwrap())
            .collect();
        assert_eq!(order, want);
        assert_eq!(text(&doc, &at), "#frame(x: 1mm)[A]");
    }
}

#[test]
fn deleting_a_frame_leaves_no_gap() {
    let mut doc = three();
    let call = doc.frames()[0].range.clone();
    let patch = doc.delete_frame(call).unwrap();
    doc.apply(&patch).unwrap();
    assert!(doc.source().contains("= Title\n\nWords"));
}
