// SPDX-License-Identifier: AGPL-3.0-or-later
//! A booklet to print and fold (#443).

use quoin_compile::{Compiler, ExportFormat, Location};

/// The booklet of `text`: how many sides it has, their size in millimetres,
/// and the file.
fn booklet(text: &str) -> (usize, (i32, i32), Vec<u8>) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let file = compiler.export(&ExportFormat::Booklet).unwrap().remove(0);
    let read = String::from_utf8_lossy(&file).into_owned();
    let boxes: Vec<(i32, i32)> = read
        .split("/MediaBox[")
        .skip(1)
        .map(|rest| {
            let mut sides = rest[..rest.find(']').unwrap()]
                .split_whitespace()
                .skip(2)
                .map(|n| (n.parse::<f64>().unwrap() / 72.0 * 25.4).round() as i32);
            (sides.next().unwrap(), sides.next().unwrap())
        })
        .collect();
    assert!(boxes.iter().all(|b| *b == boxes[0]), "{boxes:?}");
    assert!(read.contains("/Duplex/DuplexFlipShortEdge"));
    (boxes.len(), boxes[0], file)
}

#[test]
fn two_pages_go_on_each_side_of_a_sheet() {
    let five = "#set page(\"a5\")\n1 <one>\n#pagebreak()\n2\n#pagebreak()\n3\n#pagebreak()\n#link(<one>)[4]\n#pagebreak()\n5\n";
    let (sides, paper, _) = booklet(five);
    assert_eq!((sides, paper), (4, (297, 210)));
    // The paper that people have, whatever the size of the pages.
    for (page, paper) in [
        ("\"a4\"", (297, 210)),
        ("\"us-letter\"", (279, 216)),
        ("\"a6\"", (297, 210)),
        ("\"a3\", flipped: true", (297, 210)),
    ] {
        let made = booklet(&format!("#set page({page})\nWords\n"));
        assert_eq!((made.0, made.1), (2, paper), "{page}");
    }
}
