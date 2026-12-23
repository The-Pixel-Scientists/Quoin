// SPDX-License-Identifier: AGPL-3.0-or-later
//! Colours, lines, corners and pictures of frames (#189).

use quoin_source::{Border, Colour, Config, Document, EditError, FramePicture, Holds, Look, Patch};

const MM: f64 = 72.0 / 25.4;
const HEAD: &str = "#import \"quoin-frames.typ\": frame\nWords.\n\n";

fn open(call: &str) -> Document {
    Document::open(format!("{HEAD}{call}\n").as_str(), Config::default())
}

/// The frame's call after `change`, which one undo takes back.
fn after(call: &str, change: impl Fn(&Document) -> Result<Patch, EditError>) -> String {
    let mut doc = open(call);
    let before = doc.source().to_string();
    let undo = doc.apply(&change(&doc).unwrap()).unwrap();
    let now = doc.source()[HEAD.len()..].trim_end().to_string();
    // The import is code; the frame is not.
    assert_eq!(doc.locked_texts().len(), 1, "{:?}", doc.locked_texts());
    assert!(doc.frames()[0].movable, "{now}");
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), before);
    now
}

fn look(call: &str, look: &Look) -> String {
    after(call, |doc| {
        doc.set_look(doc.frames()[0].range.clone(), look)
    })
}

fn navy() -> Colour {
    Colour::new("#12263A").unwrap()
}

#[test]
fn a_look_is_written_in_the_frames_own_call() {
    let plain = "#frame(x: 1mm, y: 2mm)[Words]";
    let all = Look {
        fill: Some(Some(navy())),
        border: Some(Some(Border {
            colour: Colour::new("#ff0000"),
            width: Some(1.5),
        })),
        radius: Some(3.0 * MM),
        inset: Some(0.0),
        ellipse: Some(true),
    };
    let dressed = look(plain, &all);
    assert_eq!(
        dressed,
        "#frame(x: 1mm, y: 2mm, fill: rgb(\"#12263a\"), stroke: 1.5pt + rgb(\"#ff0000\"), radius: 3mm, inset: 0mm, shape: \"ellipse\")[Words]"
    );
    // Only what changes is written.
    let square = Look {
        ellipse: Some(false),
        ..Default::default()
    };
    assert_eq!(
        look(&dressed, &square),
        dressed.replace("ellipse", "rectangle")
    );
    // Nothing is said of what a frame never had.
    let none = Look {
        fill: Some(None),
        border: Some(None),
        radius: Some(0.0),
        inset: None,
        ellipse: Some(false),
    };
    assert_eq!(look(plain, &none), plain);
    let bare = look(&dressed, &none);
    assert!(
        bare.contains("fill: none, stroke: none, radius: 0mm"),
        "{bare}"
    );
}

#[test]
fn a_line_written_by_hand_is_owned_and_replaced() {
    for line in ["2pt + red", "red + 2pt", "1pt + luma(20)", "2pt"] {
        let call = format!("#frame(x: 1mm, stroke: {line})[Words]");
        let thin = Look {
            border: Some(Some(Border {
                colour: Some(navy()),
                width: Some(0.5),
            })),
            ..Default::default()
        };
        assert_eq!(
            look(&call, &thin),
            "#frame(x: 1mm, stroke: 0.5pt + rgb(\"#12263a\"))[Words]"
        );
    }
    let doc = open("#frame(stroke: 1pt + brand)[x]");
    assert_eq!(doc.locked_texts().last().unwrap(), &"1pt + brand");
}

#[test]
fn half_a_line_changes_and_the_other_half_stays() {
    let set = |line: &str, colour, width| {
        let border = Some(Some(Border { colour, width }));
        let look_of = Look {
            border,
            ..Default::default()
        };
        look(&format!("#frame(stroke: {line})[Words]"), &look_of)
    };
    for (line, wide, navy_blue) in [
        ("2pt + red", "3pt + red", "2pt + rgb(\"#12263a\")"),
        (
            "cmyk(0%, 9%, 9%, 0%)",
            "3pt + cmyk(0%, 9%, 9%, 0%)",
            "1pt + rgb(\"#12263a\")",
        ),
        ("0.5mm", "3pt + black", "0.5mm + rgb(\"#12263a\")"),
        ("none", "3pt + black", "1pt + rgb(\"#12263a\")"),
    ] {
        let now = |line| format!("#frame(stroke: {line})[Words]");
        assert_eq!(set(line, None, Some(3.0)), now(wide));
        assert_eq!(set(line, Some(navy()), None), now(navy_blue));
    }
}

#[test]
fn a_line_or_corners_with_more_to_them_are_left_alone() {
    let thick = Look {
        border: Some(Some(Border {
            colour: None,
            width: Some(3.0),
        })),
        ..Default::default()
    };
    for line in [
        "(paint: red, thickness: 2pt, dash: \"dashed\")",
        "1pt + brand",
        "brand",
        "1pt + rgb(\"#fff\").darken(20%)",
        "1pt + 1pt + red",
        "stroke(red)",
    ] {
        let doc = open(&format!("#frame(x: 1mm, stroke: {line})[x]"));
        let frame = &doc.frames()[0];
        assert!(frame.movable && !frame.plain_line, "{line}");
        let refused = doc.set_look(frame.range.clone(), &thick);
        assert_eq!(refused, Err(EditError::Locked), "{line}");
    }
    let doc = open("#frame(radius: (top: 3mm))[x]");
    let frame = &doc.frames()[0];
    assert!(frame.plain_line && !frame.plain_corners);
    let round = Look {
        radius: Some(3.0),
        ..Default::default()
    };
    assert_eq!(
        doc.set_look(frame.range.clone(), &round),
        Err(EditError::Locked)
    );
}

#[test]
fn values_that_are_not_colours_or_sizes_are_refused() {
    for bad in ["#12", "12263a", "#12263g", "#12263a\")", ""] {
        assert_eq!(Colour::new(bad), None, "{bad}");
    }
    let doc = open("#frame(x: 1mm)[]");
    for radius in [-1.0, f64::NAN, f64::INFINITY] {
        let look = Look {
            radius: Some(radius),
            ..Default::default()
        };
        assert_eq!(
            doc.set_look(doc.frames()[0].range.clone(), &look),
            Err(EditError::OutOfBounds)
        );
    }
}

#[test]
fn a_picture_goes_in_an_empty_frame_and_takes_the_place_of_another() {
    let fill = |call: &str, path: &str, alt: &str, crop| {
        after(call, |doc| {
            doc.fill_frame(
                doc.frames()[0].range.clone(),
                &FramePicture {
                    path: path.into(),
                    alt: alt.into(),
                    crop,
                },
            )
        })
    };
    let filled = fill(
        "#frame(x: 1mm)[ ]",
        "assets/a.png",
        "A \"big\" crane",
        false,
    );
    assert_eq!(
        filled,
        r#"#frame(x: 1mm)[#image("/assets/a.png", width: 100%, height: 100%, fit: "contain", alt: "A \"big\" crane")]"#
    );
    assert_eq!(
        open(&filled).frames()[0].holds,
        Holds::Picture(FramePicture {
            path: "/assets/a.png".into(),
            alt: "A \"big\" crane".into(),
            crop: false,
        })
    );
    assert_eq!(
        fill(&filled, "/b.png", " ", true),
        r#"#frame(x: 1mm)[#image("/b.png", width: 100%, height: 100%, fit: "cover")]"#
    );
}

#[test]
fn words_and_pictures_quoin_cannot_write_back_stay() {
    let picture = FramePicture {
        path: "a.png".into(),
        alt: String::new(),
        crop: false,
    };
    for body in [
        "Words",
        "#image(\"a.png\")",
        "#image(\"a.pdf\", page: 2, width: 100%, height: 100%)",
        "#image(name, width: 100%, height: 100%)",
        "#image(\"a.png\", width: 100%, height: 100%) and words",
    ] {
        let doc = open(&format!("#frame(x: 1mm)[{body}]"));
        let frame = doc.frames()[0].clone();
        assert_eq!(frame.holds, Holds::Words, "{body}");
        assert_eq!(
            doc.fill_frame(frame.range, &picture),
            Err(EditError::WrongKind)
        );
    }
    // Text runs through a linked frame, so it has no picture of its own.
    let doc = open("#frame(link: \"story-1\")[]");
    assert_eq!(
        doc.fill_frame(doc.frames()[0].range.clone(), &picture),
        Err(EditError::WrongKind)
    );
}
