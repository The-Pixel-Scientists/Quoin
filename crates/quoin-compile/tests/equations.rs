// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations drawn one by one for the writing (#291).

use quoin_compile::equations::EquationDrawing;
use quoin_compile::{Compiler, Location};

fn draw(files: &[(&str, &str)], file: &str, equations: &[&str]) -> Vec<Option<EquationDrawing>> {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let equations: Vec<String> = equations.iter().map(|e| e.to_string()).collect();
    compiler.draw_equations(file, &equations)
}

#[test]
fn each_is_drawn_on_its_line_and_a_broken_one_is_left() {
    let drawn = draw(
        &[("main.typ", "Words.")],
        "main.typ",
        &[
            "$x$",
            "$y$",
            "$nope$",
            "$ sum_(i=0)^n i $",
            "$x + (",
            "$a / b$",
            "$$",
        ],
    );
    let shown: Vec<bool> = drawn.iter().map(Option::is_some).collect();
    assert_eq!(shown[..6], [true, true, false, true, false, true]);
    let x = drawn[0].as_ref().unwrap();
    let y = drawn[1].as_ref().unwrap();
    let sum = drawn[3].as_ref().unwrap();
    // An x stands on the line and a y goes below it.
    assert!(x.below.abs() < 0.03, "{x:?}");
    assert!((0.1..0.4).contains(&y.below), "{y:?}");
    assert!((0.3..0.7).contains(&x.width), "{x:?}");
    assert!(sum.below > 0.5 && sum.height > 2.0, "{sum:?}");
    assert!(x.svg.contains("currentColor") && !x.svg.contains("#000000"));
}

#[test]
fn what_the_file_defines_is_known() {
    let main = "#import \"parts/short.typ\": half\n#let v = $bold(v)$\n#show math.equation: set text(fill: red)\n#show math.equation: it => panic()\n#set page(width: 1cm)\n#panic(\"not run\")\n\nWords.";
    let files = [
        ("main.typ", main),
        ("parts/short.typ", "#let half = $1/2$"),
        ("parts/one.typ", "#import \"short.typ\": *\n$half$"),
    ];
    let drawn = draw(&files, "main.typ", &["$v + half$"]);
    let v = drawn[0].as_ref().unwrap();
    assert!(!v.svg.contains("currentColor"), "its colour is kept");
    assert!(draw(&files, "parts/one.typ", &["$half$"])[0].is_some());
    assert!(draw(&files, "parts/one.typ", &["$v$ "])[0].is_some());
    assert!(draw(&files, "parts/one.typ", &["$vv$"])[0].is_none());
}
