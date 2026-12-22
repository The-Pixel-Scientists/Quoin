//! Live data (#27): the functions in `quoin-data.typ`, compiled against
//! real files, and what the data dialog is told about those files.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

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
        tex.contains("{pictures/picture1.png}% The North East leads."),
        "{tex}"
    );
    assert!(tex.contains("\\caption*{"), "{tex}");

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
