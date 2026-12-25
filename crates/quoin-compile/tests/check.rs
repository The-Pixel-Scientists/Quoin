//! What would stop somebody using the finished document (#188).

use quoin_compile::check::{Finding, Problem};
use quoin_compile::{Compiler, ExportFormat, Location};

const DOT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><circle cx="4" cy="4" r="3"/></svg>"#;

const HEAD: &str = "#set document(title: \"T\")\n#set text(lang: \"en\")\n";

/// The findings in a document of these files, and whether it exports as
/// PDF/UA-1.
fn check(files: &[(&str, &str)]) -> (Vec<Finding>, bool) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("dot.svg"), DOT).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    assert!(compiler.findings().is_empty());
    let out = compiler.compile(&Default::default());
    assert!(out.pages.is_some(), "{:?}", out.diagnostics);
    let format: ExportFormat =
        serde_json::from_value(serde_json::json!({ "kind": "pdf", "standard": "ua-1" })).unwrap();
    let findings = compiler.findings();
    (findings, compiler.export(&format).is_ok())
}

fn problems(body: &str) -> (Vec<Problem>, bool) {
    let (found, exports) = check(&[("main.typ", &format!("{HEAD}{body}"))]);
    (found.into_iter().map(|f| f.problem).collect(), exports)
}

#[test]
fn a_document_with_nothing_wrong_has_no_findings() {
    let body = r#"
#set page(header: image("dot.svg"))
= One
#outline()
== Two
#figure(image("dot.svg", alt: "A dot"), caption: [Dot])
#figure(image("dot.svg"), alt: "A dot", caption: [Dot])
#figure(table(columns: 2, table.header[Place][Count], [Hull], [2]), caption: [Places])
#figure(rect(), alt: "A box", caption: [Box])
#pdf.artifact(image("dot.svg"))
See #link("https://a.org")[the report] and https://b.org.
#math.equation(alt: "x plus one", $x + 1$)

#math.equation(block: true, alt: "x plus one", $ x + 1 $) <sum>

= Three
#pagebreak()
"#;
    assert_eq!(problems(body), (vec![], true));
}

#[test]
fn a_figure_that_floats_is_looked_at_as_any_other() {
    for scope in ["column", "parent"] {
        let set = format!("#set figure(placement: auto, scope: \"{scope}\")\n= One\n\n");
        let fine = r#"
#figure(image("dot.svg", alt: "A dot"), caption: [Dot])
#figure(image("dot.svg"), alt: "A dot")
#figure(table(columns: 2, table.header[Place][Count], [Hull], [2]), caption: [Places])
#figure(rect(), alt: "A box", caption: [Box])
"#;
        assert_eq!(problems(&(set.clone() + fine)), (vec![], true));
        let wrong = "#figure(image(\"dot.svg\"))\n\n#figure(rect())\n";
        let (mut found, _) = problems(&(set + wrong));
        found.sort_by_key(|p| format!("{p:?}"));
        assert_eq!(found, [Problem::ChartAlt, Problem::PictureAlt]);
    }
}

#[test]
fn each_problem_is_found_in_reading_order() {
    let body = r#"
== First
==== Deep
= #h(1pt)
#image("dot.svg")
#figure(rect(), caption: [A box])
$x + 1$
#table(columns: 2, [Hull], [2], [Leeds], [3])
Read more #link("https://a.org")[Here].
"#;
    let (found, exports) = problems(body);
    assert_eq!(
        found,
        vec![
            Problem::FirstHeading { level: 2 },
            Problem::SkippedHeading { level: 4, after: 2 },
            Problem::EmptyHeading,
            Problem::PictureAlt,
            Problem::ChartAlt,
            Problem::EquationAlt,
            Problem::TableHeader,
            Problem::VagueLink,
        ]
    );
    assert!(!exports);
}

#[test]
fn every_file_is_looked_at_and_named() {
    let chapter = "== Deep\n\n#image(\"/dot.svg\")\n";
    let (found, _) = check(&[
        ("main.typ", "= Main\n\n#include \"one.typ\"\n"),
        ("one.typ", chapter),
    ]);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(found[0].problem, Problem::NoTitle);
    assert_eq!(found[1].problem, Problem::NoLanguage);
    let picture = &found[2];
    assert_eq!(picture.words, "dot.svg");
    assert_eq!(
        (picture.file.as_deref(), picture.page),
        (Some("one.typ"), Some(0))
    );
    let (from, to) = picture.range.unwrap();
    assert_eq!(&chapter[from..to], "image(\"/dot.svg\")");
}

#[test]
fn the_language_of_a_passage_is_not_the_documents() {
    for body in [
        "#raw(lang: \"rust\", \"fn main() {}\")",
        "He said #text(lang: \"fr\")[bonjour].",
        "#show raw.where(lang: \"rust\"): it => it\nWords.",
        "#let code(lang: \"rust\", body) = body\n#code[Words]",
    ] {
        let main = format!("#set document(title: \"T\")\n{body}\n");
        let (found, _) = check(&[("main.typ", &main)]);
        let kinds: Vec<_> = found.into_iter().map(|f| f.problem).collect();
        assert_eq!(kinds, [Problem::NoLanguage], "{body}");
    }
}

#[test]
fn a_language_set_in_any_file_counts() {
    let (found, _) = check(&[
        (
            "main.typ",
            "#import \"look.typ\": look\n#show: look\n= Main\n",
        ),
        (
            "look.typ",
            "#let look(body) = { set document(title: \"T\"); set text(lang: \"cy\"); body }\n",
        ),
    ]);
    assert_eq!(found, vec![]);
}
