// SPDX-License-Identifier: AGPL-3.0-or-later
//! TeX maths in, Typst maths that compiles out.

mod common;

use common::check;
use quoin_import::Imported;
use quoin_import::tex_math::{convert, vocabulary};

fn compiles(equations: &[String]) {
    let main = equations
        .iter()
        .map(|e| format!("${e}$\n\n"))
        .collect::<String>();
    check(&Imported {
        main,
        ..Default::default()
    });
}

#[test]
fn every_name_it_writes_is_one_typst_knows() {
    compiles(&vocabulary());
}

#[test]
fn equations() {
    let cases = [
        ("a^2 + b^2 = c^2", "a^2 + b^2 = c^2"),
        ("x^10", "x^1 0"),
        ("x^{10}", "x^10"),
        ("e^{-x^2/2}", "e^(- x^2 \\/ 2)"),
        ("\\sqrt[3]{x+1}", "root(3, x + 1)"),
        ("\\left[0, 1\\right)", "[0, 1)"),
        ("f'(x), f''", "f' (x), f''"),
        ("\\frac{f(a, b)}{(c}", "frac(f (a\\, b), \\( c)"),
        (
            "\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}",
            "mat(delim: \"(\", 1, 2; 3, 4)",
        ),
        (
            "\\begin{aligned} a &= b \\\\ &= c \\\\ \\end{aligned}",
            "a & = b \\ & = c",
        ),
        ("\\hat{\\beta}_{\\mathrm{OLS}}", "hat(beta)_(\"OLS\")"),
        ("\\mathbf{X}^\\top", "upright(bold(X))^top"),
        (
            "\\operatorname{Var}(X \\mid Y)",
            "op(\"Var\") (X divides Y)",
        ),
        ("\\lim_{n \\to \\infty}", "lim_(n -> infinity)"),
        ("a \\not= b \\not\\in C", "a != b in.not C"),
        ("\\|x\\|_2", "‖ x ‖_2"),
        ("{}_a b", "\"\"_a b"),
        ("\\overset{!}{=}", "limits(=)^!"),
        ("a \\xrightarrow{f} b", "a stretch(->)^f b"),
        ("\\xleftarrow[n]{\\text{to}}", "stretch(<-)_n^(\"to\")"),
        ("\\underbrace{a+b}_{n}", "underbrace(a + b, n)"),
        (
            "p \\approx 0.05, n = 1{,}000",
            "p approx 0.05, n = \"1,000\"",
        ),
        ("\\left| \\frac{a}{b} \\right|", "lr(| frac(a, b) |)"),
        ("\\left\\{ a \\right.", "lr(\\{ a)"),
        ("\\left. a, b \\right|_{0}", "lr(a\\, b |)_0"),
        ("\\left\\{ a \\right\\}", "{a}"),
        ("a % note\n b", "a b"),
    ];
    for (tex, typst) in cases {
        let got = convert(tex);
        assert_eq!(got.typst, typst, "from {tex}");
        assert!(got.unknown.is_empty(), "{:?}", got.unknown);
    }
    compiles(&cases.map(|(tex, _)| convert(tex).typst));
}

#[test]
fn what_it_does_not_know_shows() {
    let got = convert("a \\foo b");
    assert_eq!(got.typst, "a \"\\\\foo\" b");
    assert_eq!(got.unknown.into_iter().collect::<Vec<_>>(), ["\\foo"]);
}

#[test]
fn anything_at_all_compiles() {
    // Pieces of TeX in every order of three, broken ones included.
    let pieces = [
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        "^",
        "_",
        "&",
        "\\\\",
        "\\frac",
        "\\sqrt",
        "\\left(",
        "\\right.",
        "\\begin{pmatrix}",
        "\\end{pmatrix}",
        "\\begin{cases}",
        "'",
        ",",
        ";",
        "#",
        "\"",
        "/",
        "\\text",
        "\\not",
        "\\",
        "x",
        "12",
        "\\hat",
        "|",
        "\\{",
        "\\underbrace",
        "\\operatorname",
        "\\begin{array}",
        "$",
        "//",
    ];
    let mut all = Vec::new();
    for a in pieces {
        for b in pieces {
            for c in pieces {
                all.push(convert(&format!("{a}{b}{c}")).typst);
            }
        }
    }
    all.sort();
    all.dedup();
    for e in &all {
        let source = format!("${e}$");
        let doc = quoin_source::Document::open(source.as_str(), Default::default());
        assert_eq!(doc.error_count(), 0, "{source}");
    }
    // Compiling them all takes a while and finds nothing more.
    compiles(&all.into_iter().step_by(5).collect::<Vec<_>>());
}
