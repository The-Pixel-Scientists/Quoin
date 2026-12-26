//! Live data (#27): the functions in `quoin-data.typ`, compiled against
//! real files, and what the data dialog is told about those files.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use quoin_compile::check::Problem;
use quoin_compile::data::{self, DATA_FILE, DATA_LIBRARY, DataDrawing};
use quoin_compile::{Compiler, ExportFormat, Location};

const SURVEY: &str = "region,share,change,n\nNorth East,0.62,0.04,\"1,204\"\nWales,0.55,-0.02,980\nScotland,0.48,0.01,1100\nSouth West,NA,-0.05,1310\n";
const RESULTS: &str = r#"{
  "response": { "rate": 0.0712, "n": 125344, "note": null },
  "waves": [{ "year": 2019, "yes": 41 }, { "year": 2021, "yes": 47, "no": 3 }],
  "by": { "age": ["16-34", "35+"], "share": [0.4, 0.6] },
  "a.b": -3
}"#;

/// A document folder for one test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, main: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("quoin-data-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("main.typ"), main).unwrap();
        fs::write(dir.join("data/survey.csv"), SURVEY).unwrap();
        fs::write(dir.join("data/results.json"), RESULTS).unwrap();
        Self(dir)
    }

    fn with_library(self) -> Self {
        fs::write(self.0.join(DATA_FILE), DATA_LIBRARY).unwrap();
        self
    }

    fn compiler(&self) -> Compiler {
        Compiler::open(&Location::find(&self.0).unwrap()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn draw(c: &Compiler, call: &str) -> DataDrawing {
    c.draw_data(&[call.to_string()], 400.0).remove(0)
}

#[test]
fn values_read_as_the_document_asks() {
    let folder = Folder::new("values", "Text.");
    let c = folder.compiler();
    for (call, text) in [
        (
            r#"data-value("/data/results.json", "response.rate")"#,
            "0.0712",
        ),
        (
            r#"data-value("/data/results.json", "response.rate", percent: true)"#,
            "7.1%",
        ),
        (
            r#"data-value("/data/results.json", "response.rate", percent: true, digits: 0)"#,
            "7%",
        ),
        (
            r#"data-value("/data/results.json", "response.n")"#,
            "125344",
        ),
        (
            r#"data-value("/data/results.json", "response.n", thousands: ",")"#,
            "125,344",
        ),
        // A year is never given a comma it was not asked to have.
        (
            r#"data-value("/data/results.json", "waves.2.year")"#,
            "2021",
        ),
        (r#"data-value("/data/results.json", ("a.b",))"#, "−3"),
        (
            r#"data-value("/data/results.json", "waves", row: 2, column: "yes")"#,
            "47",
        ),
        (
            r#"data-value("/data/survey.csv", row: "Wales", column: "change", digits: 3)"#,
            "−0.020",
        ),
        // As the file writes it, unless asked otherwise.
        (
            r#"data-value("/data/survey.csv", row: 1, column: "n")"#,
            "1,204",
        ),
        (
            r#"data-value("/data/survey.csv", row: 1, column: "n", digits: 1)"#,
            "1204.0",
        ),
        (
            r#"data-value("/data/survey.csv", row: 1, column: "region")"#,
            "North East",
        ),
    ] {
        let got = draw(&c, call);
        assert_eq!(got.problem, None, "{call}");
        assert_eq!(got.text, text, "{call}");
    }
}

#[test]
fn what_is_missing_is_said_and_never_guessed() {
    let folder = Folder::new("missing", "Text.");
    let c = folder.compiler();
    for (call, why) in [
        (
            r#"data-value("/data/survey.csv", row: "Wales", column: "sahre")"#,
            r#"There is no column "sahre" in data/survey.csv. It has "region", "share", "change" and "n""#,
        ),
        (
            r#"data-value("/data/survey.csv", row: "Kent", column: "share")"#,
            r#"No row in data/survey.csv starts with "Kent""#,
        ),
        (
            r#"data-value("/data/survey.csv", row: 9, column: "share")"#,
            "data/survey.csv has no row 9. It has 4",
        ),
        (
            r#"data-value("/data/survey.csv", row: "South West", column: "share")"#,
            "That value is empty in data/survey.csv",
        ),
        (
            r#"data-value("/data/results.json", "response.rat")"#,
            r#""rat" is not in data/results.json. It has "rate", "n" and "note""#,
        ),
        (
            r#"data-value("/data/results.json", "waves.0.year")"#,
            "data/results.json has no item 0. It has 2",
        ),
        (
            r#"data-value("/data/results.json", "waves")"#,
            "That part of data/results.json holds several values. Name one of them",
        ),
        (
            r#"data-chart("/data/survey.csv", x: "share", y: "region")"#,
            r#""North East" in the column "region" of data/survey.csv is not a number, so it cannot be drawn"#,
        ),
    ] {
        assert_eq!(draw(&c, call).problem.as_deref(), Some(why), "{call}");
    }
    let gone = draw(&c, r#"data-value("/data/gone.csv", row: 1, column: "a")"#);
    assert!(gone.problem.unwrap().starts_with("file not found"));
}

#[test]
fn signs_in_the_file_stay_with_their_numbers() {
    let folder = Folder::new("signs", "Text.");
    fs::write(
        folder.0.join("data/signs.csv"),
        "place,share,cost,part,plain,none\nWales,62%,\"£1,200.50\",0.5,5,0\nKent,7.25 %,-£30,45%,6,£30\n",
    )
    .unwrap();
    let c = folder.compiler();
    let value = |row: &str, column: &str, more: &str| {
        let call =
            format!(r#"data-value("/data/signs.csv", row: "{row}", column: "{column}"{more})"#);
        let drawn = draw(&c, &call);
        assert_eq!(drawn.problem, None, "{call}");
        drawn.text
    };
    assert_eq!(value("Wales", "share", ""), "62%");
    assert_eq!(value("Wales", "share", ", percent: true"), "62%");
    assert_eq!(value("Wales", "share", ", digits: 0"), "62%");
    assert_eq!(value("Kent", "share", ", percent: true"), "7.25 %");
    assert_eq!(value("Kent", "share", ", digits: 1"), "7.3 %");
    assert_eq!(value("Wales", "cost", ", digits: 0"), "£1201");
    assert_eq!(
        value("Wales", "cost", r#", digits: 2, thousands: ",""#),
        "£1,200.50"
    );
    assert_eq!(value("Kent", "cost", ", digits: 2"), "\u{2212}£30.00");
    assert_eq!(value("Wales", "part", ", percent: true"), "50%");

    let chart = |y: &str, more: &str| {
        let call =
            format!(r#"data-chart("/data/signs.csv", kind: "bar", x: "place", y: {y}{more})"#);
        let drawn = draw(&c, &call);
        assert_eq!(drawn.problem, None, "{call}");
        drawn.text
    };
    for more in ["", ", percent: true"] {
        let text = chart("\"share\"", more);
        assert!(text.contains("62%") && !text.contains("6,200"), "{text}");
    }
    let text = chart("\"cost\"", "");
    assert!(text.contains("£1,200.5"), "{text}");
    // Shares written both ways in one column are drawn to one scale.
    let text = chart("\"part\"", ", percent: true");
    assert!(text.contains("50%") && text.contains("45%"), "{text}");
    // Numbers of two kinds are never put on one scale.
    let refused = |y: &str, more: &str| {
        draw(
            &c,
            &format!(r#"data-chart("/data/signs.csv", x: "place", y: {y}{more})"#),
        )
        .problem
        .unwrap()
    };
    let why = refused("\"part\"", "");
    assert!(why.contains("have a % and others do not"), "{why}");
    for more in ["", ", percent: true"] {
        let why = refused("(\"cost\", \"share\")", more);
        assert!(why.contains("different signs, \"£\" and \"%\""), "{why}");
        let why = refused("(\"cost\", \"plain\")", more);
        assert!(why.contains("different signs, \"£\"."), "{why}");
    }
    // Nothing needs no sign.
    let text = chart("\"none\"", "");
    assert!(text.contains("£30") && text.contains("£0"), "{text}");
}

#[test]
fn a_table_shows_what_a_cell_holds_whatever_it_is() {
    let folder = Folder::new("nested", "Text.");
    fs::write(
        folder.0.join("data/nested.json"),
        r#"[{ "place": "Wales", "waves": [1, 2] }, { "place": "Kent", "waves": { "a": true } }]"#,
    )
    .unwrap();
    let drawn = draw(&folder.compiler(), r#"data-table("/data/nested.json")"#);
    assert_eq!(drawn.problem, None);
    assert!(drawn.text.contains("(1, 2)"), "{}", drawn.text);
}

#[test]
fn a_column_of_numbers_some_only_bounded_or_hidden_stands_to_the_right() {
    let folder = Folder::new(
        "bounded",
        r#"#import "/quoin-data.typ": data-table
#let t = data-table("/data/p.json")
#assert.eq(range(5).map(x => (t.align)(x, 1)), (left, right, right, left, left))
#t"#,
    )
    .with_library();
    fs::write(
        folder.0.join("data/p.json"),
        r#"[["", "p", "Count", "Note", "Hidden"], ["Sex", "<.001", "12", "< 5 people", "*"], ["Age", ".034", "*", "3", "*"]]"#,
    )
    .unwrap();
    let said = folder.compiler().compile(&HashSet::new()).diagnostics;
    assert!(said.is_empty(), "{said:?}");
    let drawn = draw(&folder.compiler(), r#"data-table("/data/p.json")"#);
    assert!(drawn.text.contains("<.001 12"), "{}", drawn.text);
}

#[test]
fn columns_of_one_name_are_never_mixed_up() {
    let folder = Folder::new("twice", "Text.");
    fs::write(
        folder.0.join("data/twice.csv"),
        "place,Total,Total\nWales,1,2\n",
    )
    .unwrap();
    let c = folder.compiler();
    let all = draw(&c, r#"data-table("/data/twice.csv")"#);
    assert_eq!(all.text, "place Total Total Wales 1 2");
    for call in [
        r#"data-table("/data/twice.csv", columns: ("place", "Total"))"#,
        r#"data-value("/data/twice.csv", row: 1, column: "Total")"#,
        r#"data-chart("/data/twice.csv", x: "place", y: "Total")"#,
    ] {
        assert_eq!(
            draw(&c, call).problem.as_deref(),
            Some(
                r#"2 columns in data/twice.csv are called "Total". Give each a name of its own in the file"#
            ),
            "{call}"
        );
    }
}

#[test]
fn a_row_is_found_beside_records_without_a_name() {
    let folder = Folder::new("nameless", "Text.");
    fs::write(
        folder.0.join("data/some.json"),
        r#"[{ "place": "Wales", "n": 2 }, { "n": 3 }, { "place": null, "n": 4 }, { "place": true, "n": 5 }, { "place": 7, "n": 6 }]"#,
    )
    .unwrap();
    let c = folder.compiler();
    for (row, n) in [("Wales", "2"), ("true", "5"), ("7", "6")] {
        let call = format!(r#"data-value("/data/some.json", row: "{row}", column: "n")"#);
        let drawn = draw(&c, &call);
        assert_eq!((drawn.text.as_str(), drawn.problem), (n, None), "{row}");
    }
    let gone = draw(
        &c,
        r#"data-value("/data/some.json", row: "Kent", column: "n")"#,
    );
    assert_eq!(
        gone.problem.as_deref(),
        Some(r#"No row in data/some.json starts with "Kent""#)
    );
    for call in [
        r#"data-table("/data/some.json")"#,
        r#"data-chart("/data/some.json", x: "place", y: "n")"#,
    ] {
        assert_eq!(draw(&c, call).problem, None, "{call}");
    }
}

#[test]
fn tables_and_every_kind_of_chart_draw() {
    let folder = Folder::new("charts", "Text.");
    let c = folder.compiler();
    let table = draw(
        &c,
        r#"data-table("/data/survey.csv", columns: ("region", "share"), headings: ("Region", "Share"), percent: true, rows: 2)"#,
    );
    assert_eq!(table.problem, None);
    assert_eq!(table.text, "Region Share North East 62% Wales 55%");
    assert!(table.svg.is_some());

    for kind in ["column", "bar", "line", "points"] {
        // Bars below zero, a missing value, several columns, a narrow page.
        for (width, call) in [
            (
                400.0,
                format!(
                    r#"data-chart("/data/survey.csv", kind: "{kind}", x: "n", y: "change", percent: true)"#
                ),
            ),
            (
                400.0,
                format!(
                    r#"data-chart("/data/survey.csv", kind: "{kind}", x: "n", y: ("share", "change"), names: ("Now", "Change"), x-title: "Region", y-title: "Share")"#
                ),
            ),
            (
                90.0,
                format!(
                    r#"data-chart("/data/results.json", at: "waves", kind: "{kind}", x: "year", y: "yes")"#
                ),
            ),
        ] {
            let got = c.draw_data(std::slice::from_ref(&call), width).remove(0);
            assert_eq!(got.problem, None, "{call}");
            assert!(got.svg.is_some_and(|s| s.contains("<path")), "{call}");
            assert!((got.width - width).abs() < 0.01, "{call}");
            // The key names the columns when there are several.
            assert_eq!(got.text.contains("Now"), call.contains("Now"), "{call}");
        }
    }
    // One value, all of them the same, or all of them nothing.
    fs::write(folder.0.join("data/flat.csv"), "a,b,c\nx,5,0\n").unwrap();
    let c = folder.compiler();
    for kind in ["column", "bar", "line"] {
        for y in ["b", "c"] {
            let call = format!(r#"data-chart("/data/flat.csv", kind: "{kind}", x: "a", y: "{y}")"#);
            assert_eq!(draw(&c, &call).problem, None, "{call}");
        }
    }
}

#[test]
fn the_page_follows_the_file() {
    let main = "#import \"/quoin-data.typ\": data-value, data-table, data-chart\nIn Wales #data-value(\"/data/survey.csv\", row: \"Wales\", column: \"share\", percent: true) agreed.\n";
    let folder = Folder::new("follows", main).with_library();
    let mut c = folder.compiler();
    let first = c.compile(&HashSet::new());
    assert_eq!(first.diagnostics, vec![]);
    assert!(c.page_text(0).unwrap().contains("55%"));

    fs::write(
        folder.0.join("data/survey.csv"),
        SURVEY.replace("0.55", "0.58"),
    )
    .unwrap();
    c.refresh();
    c.compile(&HashSet::new());
    assert!(c.page_text(0).unwrap().contains("58%"));

    // The column goes: Typst stops, and the problem points at the
    // person's own call, not at the function's code.
    fs::write(
        folder.0.join("data/survey.csv"),
        SURVEY.replace("share", "agree"),
    )
    .unwrap();
    c.refresh();
    let broken = c.compile(&HashSet::new());
    assert!(broken.pages.is_none());
    let d = &broken.diagnostics[0];
    assert!(
        d.message.starts_with("There is no column \"share\""),
        "{d:?}"
    );
    assert_eq!(d.file.as_deref(), Some("main.typ"));
    let (from, to) = d.range.unwrap();
    assert!(
        main[from..to].starts_with("data-value("),
        "{}",
        &main[from..to]
    );
}

#[test]
fn a_chart_with_no_alt_text_is_found_and_a_table_is_not_taken_for_one() {
    // Issue #271: the names along its axes passed for words.
    for (more, kinds) in [("", 1), (", alt: \"Bars.\"", 0)] {
        let main = format!(
            "#set document(title: \"T\")\n#set text(lang: \"en\")\n#import \"/quoin-data.typ\": *\n= Results\n#figure(data-chart(\"/data/survey.csv\", x: \"region\", y: (\"n\", \"share\"), x-title: \"Region\"), caption: [People]{more})\n#figure(data-table(\"/data/survey.csv\"), caption: [All of it])\n"
        );
        let folder = Folder::new("alt", &main).with_library();
        let mut c = folder.compiler();
        assert!(c.compile(&Default::default()).pages.is_some());
        let found = c.findings();
        assert_eq!(found.len(), kinds, "{found:?}");
        assert!(
            found
                .iter()
                .all(|f| f.problem == Problem::ChartAlt && f.words == "People")
        );
    }
}

#[test]
fn a_document_with_live_data_exports() {
    let main = "#set document(title: \"T\")\n#set text(lang: \"en\")\n#import \"/quoin-data.typ\": *\n= Results\n#figure(data-chart(\"/data/survey.csv\", x: \"region\", y: \"n\"), caption: [People], alt: \"Bars.\")\n#figure(data-table(\"/data/survey.csv\"), caption: [All of it])\n";
    let folder = Folder::new("exports", main).with_library();
    let mut c = folder.compiler();
    for standard in ["ua-1", "a-2b"] {
        let format: ExportFormat =
            serde_json::from_str(&format!(r#"{{"kind":"pdf","standard":"{standard}"}}"#)).unwrap();
        assert!(c.export(&format).unwrap()[0].starts_with(b"%PDF"));
    }
    let page = String::from_utf8(c.export(&ExportFormat::Html).unwrap().remove(0)).unwrap();
    assert!(page.contains("<svg"), "the chart is a drawing in the page");
    assert!(page.contains("<table"), "the table is a table");
    assert!(!c.export(&ExportFormat::Docx).unwrap()[0].is_empty());
}

#[test]
fn the_dialog_is_told_what_is_in_each_file() {
    let folder = Folder::new("listing", "Text.");
    let root = &folder.0;
    let survey = data::read(root, "data/survey.csv");
    assert_eq!(survey.problem, None);
    let t = &survey.tables[0];
    let columns: Vec<_> = t
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.numeric))
        .collect();
    assert_eq!(
        columns,
        [
            ("region", false),
            ("share", true),
            ("change", true),
            ("n", true)
        ]
    );
    assert_eq!((t.count, t.rows[1][0].as_str()), (4, "Wales"));

    let results = data::read(root, "data/results.json");
    let tables: Vec<_> = results
        .tables
        .iter()
        .map(|t| (t.at.join("/"), t.columns.len(), t.count))
        .collect();
    assert_eq!(tables, [("waves".into(), 3, 2), ("by".into(), 2, 2)]);
    let values: Vec<_> = results
        .values
        .iter()
        .map(|v| (v.at.join("/"), v.text.as_str()))
        .collect();
    assert_eq!(
        values,
        [
            ("response/rate".into(), "0.0712"),
            ("response/n".into(), "125344"),
            ("a.b".into(), "-3")
        ]
    );

    for (name, text, why) in [
        ("semi.csv", "a;b\n1;2\n", None),
        (
            "ragged.csv",
            "a,b\n1,2,3\n",
            Some("Row 2 has 3 cells where the first has 2."),
        ),
        ("empty.csv", "", Some("There is nothing in it yet.")),
        (
            "bad.json",
            "{\n\"a\": }",
            Some("It is not JSON: line 2 has a mistake in it."),
        ),
    ] {
        fs::write(root.join(name), text).unwrap();
        let got = data::read(root, name);
        assert_eq!(got.problem.as_deref(), why, "{name}");
    }
    assert_eq!(data::read(root, "semi.csv").tables[0].columns.len(), 2);
    fs::write(root.join("latin.csv"), b"a,b\n\xe9,1\n").unwrap();
    assert!(
        data::read(root, "latin.csv")
            .problem
            .unwrap()
            .contains("UTF-8")
    );
}

/// One part of a .docx or .zip.
fn part(file: &[u8], name: &str) -> Vec<u8> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut bytes = Vec::new();
    zip.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn every_text_export_gets_the_chart_as_a_picture_with_its_alt_text() {
    let main = r#"#import "/quoin-data.typ": data-value, data-table, data-chart

#figure(
  data-chart("/data/survey.csv", x: "region", y: "share"),
  caption: [Trust by region],
  alt: "The North East leads.",
)

#data-table("/data/survey.csv")

#data-chart("/data/survey.csv", x: "region", y: "n")
"#;
    let folder = Folder::new("written", main).with_library();
    let mut c = folder.compiler();

    let word = c.export(&ExportFormat::Docx).unwrap().remove(0);
    let doc = String::from_utf8(part(&word, "word/document.xml")).unwrap();
    assert!(!doc.contains("drawn element"), "{doc}");
    assert!(doc.contains("descr=\"The North East leads.\""), "{doc}");
    // The second chart has no alt text, and does not borrow the first's.
    assert_eq!(doc.matches("The North East leads.").count(), 2, "{doc}");
    assert!(doc.contains(">Wales</w:t>"), "{doc}");
    let png = part(&word, "word/media/picture1.png");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    // 15 cm and 2 points of room each side, at three pixels to the point.
    assert_eq!(width, 1288);
    assert!(!part(&word, "word/media/picture2.png").is_empty());

    let zip = c.export(&ExportFormat::Latex).unwrap().remove(0);
    let tex = String::from_utf8(part(&zip, "main.tex")).unwrap();
    assert!(
        tex.contains(",alt={The North East leads.}]{pictures/picture1.png}"),
        "{tex}"
    );
    assert!(tex.contains("\\caption{"), "{tex}");

    let deck = c.export(&ExportFormat::Pptx).unwrap().remove(0);
    let slide = String::from_utf8(part(&deck, "ppt/slides/slide1.xml")).unwrap();
    assert_eq!(
        slide.matches("descr=\"The North East leads.\"").count(),
        1,
        "{slide}"
    );

    let book = c.export(&ExportFormat::Epub).unwrap().remove(0);
    let page = String::from_utf8(part(&book, "book/text-001.xhtml")).unwrap();
    assert_eq!(
        page.matches("<svg role=\"img\" aria-label=\"The North East leads.\"")
            .count(),
        1,
        "{page}"
    );
    assert!(!part(&zip, "pictures/picture2.png").is_empty());
}
