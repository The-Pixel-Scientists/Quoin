//! Another template for a document that is written already (#368).

use std::collections::HashSet;

use quoin_source::{Config, Document, Stays, Switch, names_in};

const REPORT: &str = include_str!("../../../src-tauri/starters/report/main.typ");
const LETTER: &str = include_str!("../../../src-tauri/starters/letter/main.typ");

/// The settings and names of a shipped template.
fn template(id: &str) -> (Config, Document, Vec<String>, String) {
    let dir = format!(
        "{}/../../src-tauri/starters/{id}",
        env!("CARGO_MANIFEST_DIR")
    );
    let read = |f: &str| std::fs::read_to_string(format!("{dir}/{f}")).unwrap();
    let mut config = Config::default();
    config
        .add_declarations(&read("template/typst.toml"))
        .unwrap();
    let lib = read("template/lib.typ");
    let main = Document::open(read("main.typ"), config.clone());
    (config, main, names_in(&lib), lib)
}

fn moved(source: &str, from: Option<&str>, to: &str) -> Result<String, Stays> {
    let (_, main, names, lib) = template(to);
    let (config, had) = from.map_or((Config::default(), Vec::new()), |id| {
        let (config, _, names, _) = template(id);
        (config, names)
    });
    let mut sketch = HashSet::new();
    for id in [
        "report", "letter", "briefing", "minutes", "poster", "article",
    ] {
        sketch.extend(template(id).1.sketch());
    }
    let switch = Switch {
        gone: had.into_iter().filter(|n| !names.contains(n)).collect(),
        sketch,
        contents: lib.contains("outline("),
    };
    let text = Document::open(source, config).in_template(&main, &switch)?;
    // Whatever moves, the file has to hold together.
    let (config, ..) = template(to);
    let doc = Document::open(&text, config);
    assert_eq!(doc.error_count(), 0, "{text}");
    Ok(text)
}

/// `source` with something in the slot `name`.
fn fill(source: &str, name: &str, text: &str) -> String {
    let marker = format!("#slot(\"{name}\")\n");
    assert!(source.contains(&marker), "{name}");
    source.replacen(&marker, &format!("{marker}\n{text}\n"), 1)
}

/// What `text` has in the slot `name`.
fn held(text: &str, name: &str) -> String {
    let marker = format!("#slot(\"{name}\")");
    let after = text
        .split_once(&marker)
        .unwrap_or_else(|| panic!("no {name} in {text}"))
        .1;
    after.split("#slot(").next().unwrap().trim().to_string()
}

const FROM_WORD: &str = r##"#set document(title: "Harbours in winter", author: "Ada Byrne")
#set page(paper: "a4", margin: 2.5cm, numbering: "1", header: [Harbours in winter])
#set text(lang: "cy", region: "gb", size: 11.5pt)
#show link: it => if type(it.dest) == str { underline(it) } else { it }
#show selector(heading).or(title): set text(fill: rgb("#365f91"))
#set par(justify: true)
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")

#import "/quoin-styles.typ": term

#title[Harbours in _winter_]

#align(center)[_Draft for the trustees_]

#outline()

#pagebreak()

= Executive summary

Crews turn back early.

== In one line

Mind the #term[swell].

= What we found

See #ref(<how>). // Ask Bea about this.

#figure(image("assets/a.png", alt: "A quay"), caption: [The quay]) <fig-quay>

= How it was done <how>

On the quay.
"##;

#[test]
fn a_report_from_word_takes_the_report_template() {
    let text = moved(FROM_WORD, None, "report").unwrap();
    assert_eq!(held(&text, "title"), "Harbours in _winter_");
    assert_eq!(
        held(&text, "summary"),
        "Crews turn back early.\n\n== In one line\n\nMind the #term[swell]."
    );
    let body = held(&text, "body");
    assert_eq!(held(&text, "subtitle"), "_Draft for the trustees_");
    assert!(body.starts_with("= What we found"), "{body}");
    // The template has a list of contents of its own.
    assert!(!text.contains("#outline("), "{text}");
    assert!(!text.contains("#pagebreak()"), "{text}");
    assert!(body.contains("// Ask Bea about this.") && body.ends_with("On the quay."));
    assert!(!body.contains("#prompt"), "{body}");
    // The look gives way, and what the document says of itself stays.
    for gone in [
        "11.5pt",
        "margin",
        "justify",
        "365f91",
        "underline",
        "title: \"",
    ] {
        assert!(!text.contains(gone), "{gone} in {text}");
    }
    for kept in [
        "author: \"Ada Byrne\"",
        "lang: \"cy\"",
        "numbering: \"1.1\"",
        "math.equation",
        "header: [Harbours in winter]",
        "#import \"/quoin-styles.typ\": term",
    ] {
        assert_eq!(text.matches(kept).count(), 1, "{kept} in {text}");
    }
    // Typst has no page settings below the call that lays the pages out.
    assert!(
        text.rfind("\n#set ") < text.find("\n#show: report"),
        "{text}"
    );
    // Where there is no place for a line under the title it stays with the rest.
    let article = moved(FROM_WORD, None, "article").unwrap();
    let body = held(&article, "body");
    assert!(
        body.starts_with("#align(center)[_Draft for the trustees_]\n\n#outline()"),
        "{body}"
    );
    // An empty slot is as it is in a new document.
    assert_eq!(held(&text, "byline"), "");
    // Where there is no place for a line under the title it stays with the rest.
    let article = moved(FROM_WORD, None, "article").unwrap();
    let body = held(&article, "body");
    let first = "#align(center)[_Draft for the trustees_]\n\n#outline()";
    assert!(body.starts_with(first), "{body}");
}

#[test]
fn a_first_section_that_is_the_summary_goes_to_its_place() {
    let put = |source: &str| moved(source, None, "report").unwrap();
    // The page break after it is still before the first chapter, and there
    // is never an empty page.
    let paged =
        "#title[T]\n\n#pagebreak()\n\n= Summary\n\nShort.\n\n#pagebreak()\n\n= One\n\nWords.\n";
    let text = put(paged);
    assert_eq!(held(&text, "summary"), "Short.");
    assert_eq!(held(&text, "body"), "#pagebreak()\n\n= One\n\nWords.");
    let text = put(&paged.replacen("#pagebreak()\n\n", "", 1));
    assert_eq!(held(&text, "summary"), "Short.");
    assert_eq!(held(&text, "body"), "#pagebreak()\n\n= One\n\nWords.");
    // The whole document may be a summary.
    let text = put("#title[T]\n\n= Summary\n\nShort.\n");
    assert_eq!(held(&text, "summary"), "Short.");
    // One with pages in it, one that is long, one that something refers to
    // and one further on are parts of the document like any other.
    let long = format!("#title[T]\n\n= Summary\n\n{}\n", "Long words. ".repeat(400));
    for source in [
        "#title[T]\n\n= Summary\n\nA.\n\n#pagebreak()\n\nB.\n",
        long.as_str(),
        "#title[T]\n\n= Summary <s>\n\nA.\n",
        "#title[T]\n\n= One\n\nA.\n\n= Summary\n\nB.\n",
    ] {
        let text = put(source);
        assert_eq!(held(&text, "summary"), "", "{text}");
        assert!(held(&text, "body").contains("= Summary"), "{text}");
    }
}

#[test]
fn no_words_are_lost_between_any_two_templates() {
    let ids = [
        "report",
        "article",
        "letter",
        "invoice",
        "agreement",
        "certificate",
        "leaflet",
        "cv",
        "minutes",
        "thesis",
        "briefing",
        "newsletter",
        "play",
        "poster",
    ];
    for from in ids {
        let (config, main, ..) = template(from);
        let mut source = main.source().to_string();
        let slots = Document::open(&source, config).slots();
        for s in &slots {
            source = fill(&source, &s.name, &format!("Words of the {}.", s.name));
        }
        for to in ids {
            let text =
                moved(&source, Some(from), to).unwrap_or_else(|e| panic!("{from} to {to}: {e:?}"));
            for s in &slots {
                let words = format!("Words of the {}.", s.name);
                assert_eq!(text.matches(&words).count(), 1, "{from} to {to}: {text}");
            }
            // Never the old template's questions among the new.
            let (_, new, ..) = template(to);
            for line in text.lines().filter(|l| l.starts_with("#prompt")) {
                assert!(new.source().contains(line), "{from} to {to}: {line}");
            }
        }
    }
}

#[test]
fn a_document_with_nothing_written_is_a_new_one() {
    assert_eq!(moved(REPORT, Some("report"), "letter").unwrap(), LETTER);
    let titled = fill(REPORT, "title", "The north wall");
    let text = moved(&titled, Some("report"), "letter").unwrap();
    assert_eq!(held(&text, "subject"), "The north wall");
    assert!(held(&text, "body").contains("#prompt[Dear name,]"));
}

#[test]
fn the_part_with_the_same_meaning_is_found() {
    let mut source = fill(REPORT, "title", "The north wall");
    source = fill(&source, "summary", "It leaks.");
    source = fill(&source, "byline", "Ada Byrne");
    source = source.replace(
        "#prompt[Why the work was done, and what was known before it.]",
        "It is old.",
    );
    let text = moved(&source, Some("report"), "article").unwrap();
    assert_eq!(held(&text, "authors"), "Ada Byrne");
    assert_eq!(held(&text, "abstract"), "It leaks.");
    // Headings that nothing was written under were never the writer's.
    assert_eq!(held(&text, "body"), "= Background\n\nIt is old.");
    // Headings of their own stay, with nothing under them too.
    let own = source.replace("= Findings", "= What the divers saw");
    let text = moved(&own, Some("report"), "article").unwrap();
    assert_eq!(
        held(&text, "body"),
        "= Background\n\nIt is old.\n\n= What the divers saw"
    );
}

#[test]
fn a_style_the_new_template_lacks_comes_off() {
    let source = REPORT.replace(
        "#prompt[Why the work was done, and what was known before it.]",
        "#key-point[Fix the *bollards* first.]\n\nThen the rest.",
    );
    let text = moved(&source, Some("report"), "article").unwrap();
    assert!(
        held(&text, "body").contains("\n\nFix the *bollards* first.\n\nThen"),
        "{text}"
    );
    let source = REPORT.replace(
        "#prompt[Why the work was done, and what was known before it.]",
        "The size is #look.fonts.size and `key-point` is a word.\n\n#text(fill: colour(look, \"accent\"))[Blue]",
    );
    // Both have `look` and `colour`.
    assert!(moved(&source, Some("report"), "article").is_ok());
    // One of the document's own by the same name is no business of a template's.
    let own = REPORT.replace(
        "= Background",
        "#let key-point(body) = emph(body)\n\n#key-point[Mine]",
    );
    let text = moved(&own, Some("report"), "article").unwrap();
    assert!(text.contains("#key-point[Mine]"), "{text}");
    let source = source.replace("#look.fonts.size", "#key-point.with(width: 2pt)[x]");
    assert_eq!(
        moved(&source, Some("report"), "article"),
        Err(Stays::Uses("key-point".into()))
    );
}

#[test]
fn a_look_with_words_in_it_is_left_alone() {
    let ieee = "#import \"@preview/charged-ieee:0.1.3\": ieee\n#show: ieee.with(title: [Tides], abstract: [They turn.])\n\n= One\n";
    assert_eq!(
        moved(ieee, None, "report"),
        Err(Stays::LaidOut("ieee".into()))
    );
    let plain = "#title[Tides]\n\nThey turn.\n";
    let nowhere = Document::open(plain, Config::default());
    let to = Document::open(plain, Config::default());
    assert_eq!(
        nowhere.in_template(&to, &Switch::default()),
        Err(Stays::NoSlots)
    );
}

#[test]
fn speeches_are_plain_words_in_another_template() {
    // #520. Another template has no style for them, and none of the play's
    // questions.
    let play = template("play").1.source().to_string();
    let said = "#character[Rosa]\n\n#speech[It was *here*.]\n\n#prompt(style: character)[Name]";
    let play = play.replacen("#prompt(style: character)[Name]", said, 1);
    let text = moved(&play, Some("play"), "report").unwrap();
    assert!(text.contains("\nRosa\n\nIt was *here*.\n"), "{text}");
    assert!(
        !text.contains("style:") && !text.contains("speech"),
        "{text}"
    );
}
