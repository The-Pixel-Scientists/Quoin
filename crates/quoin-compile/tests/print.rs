// SPDX-License-Identifier: AGPL-3.0-or-later
//! A PDF for a print shop (#310).

use quoin_compile::{Compiler, ExportFormat, Location};

fn print(text: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let file = compiler.export(&ExportFormat::Print).unwrap().remove(0);
    // What is added is at the end, and is plain text but for the page's own
    // drawing.
    String::from_utf8_lossy(&file).into_owned()
}

/// The boxes of each page that was written anew, in whole millimetres.
fn boxes(file: &str, name: &str) -> Vec<Vec<i32>> {
    file.split(&format!("/{name}["))
        .skip(1)
        .map(|rest| {
            rest[..rest.find(']').unwrap()]
                .split_whitespace()
                .map(|n| (n.parse::<f64>().unwrap() / 72.0 * 25.4).round() as i32)
                .collect()
        })
        .collect()
}

#[test]
fn each_page_has_room_round_it_and_marks() {
    let file = print(
        "#set page(width: 100mm, height: 80mm)\nWords #link(\"https://a.org\")[link]\n\
         #page(flipped: true)[On its side]\n#page(bleed: 5mm)[Its own]\n",
    );
    assert_eq!(
        boxes(&file, "TrimBox")[1..],
        [[0, 0, 100, 80], [0, 0, 80, 100], [5, 5, 105, 85]]
    );
    assert_eq!(
        boxes(&file, "BleedBox"),
        [[-3, -3, 103, 83], [-3, -3, 83, 103], [0, 0, 110, 90]]
    );
    let paper = boxes(&file, "MediaBox");
    assert_eq!(
        paper[paper.len() - 3..],
        [[-9, -9, 109, 89], [-9, -9, 89, 109], [-6, -6, 116, 96]]
    );
    let end = &file[file.find("/BleedBox").unwrap()..];
    assert!(!end.contains("/Annots"), "links are for a screen");
    // Eight marks on each page, and the page with eight of itself, mirrored.
    // The last has a bleed of its own on every side.
    assert_eq!(file.matches(" l S\n").count(), 3 * 8);
    assert_eq!(file.matches("/Page Do\n").count(), 2 * 9 + 1);
}

#[test]
fn the_page_is_mirrored_over_its_own_edges() {
    let file = print("#set page(width: 72pt, height: 144pt)\nWords\n");
    for one in [
        // Left, right and a corner.
        "-8.504 0.000 8.504 144.000 re W n\n-1 0 0 1 0.000 0.000 cm\n/Page Do",
        "72.000 0.000 8.504 144.000 re W n\n-1 0 0 1 144.000 0.000 cm\n/Page Do",
        "72.000 144.000 8.504 8.504 re W n\n-1 0 0 -1 144.000 288.000 cm\n/Page Do",
    ] {
        assert!(file.contains(one), "{one}");
    }
}

#[test]
fn a_side_with_a_bleed_of_its_own_is_left_to_it() {
    // Colour that can be seen through would be darker over a copy of itself.
    let file = print(
        "#set page(width: 72pt, height: 144pt, bleed: (left: 10pt, right: 2pt))\n\
         #place(left, dx: -30pt, rect(width: 40pt, height: 20pt, fill: rgb(0, 0, 255, 128)))\n",
    );
    assert!(
        file.contains(
            "/BleedBox[0.000 -8.504 90.504 152.504]/TrimBox[10.000 0.000 82.000 144.000]"
        ),
        "{}",
        &file[file.find("/BleedBox").unwrap()..]
    );
    let looks = &file[file.find("re W n").unwrap()..];
    // The page is cut off where a copy begins, so that no two lie on each other.
    assert!(file.contains("0.000 0.000 82.000 144.000 re W n\n1 0 0 1 0.000 0.000 cm"));
    assert_eq!(looks.matches("/Page Do\n").count(), 6);
    // Above and below, from the end of that bleed. Nothing to the left alone.
    assert!(file.contains("0.000 144.000 82.000 8.504 re W n\n1 0 0 -1 0.000 288.000 cm"));
    assert!(file.contains("82.000 0.000 8.504 144.000 re W n\n-1 0 0 1 164.000 0.000 cm"));
    assert!(!file.contains("0.000 0.000 10.000 144.000 re"));
}
