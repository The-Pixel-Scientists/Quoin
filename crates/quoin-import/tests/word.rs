// SPDX-License-Identifier: AGPL-3.0-or-later
//! Word documents become Typst that compiles and the visual editor can
//! edit (#26). Most are written here by hand, as small as shows the point;
//! `word/harbour.docx` is a whole report, saved by LibreOffice.

mod common;

use std::io::{Cursor, Write};

use common::{Folder, check, styles};
use quoin_import::{Imported, import};
use zip::write::SimpleFileOptions;

const NAMES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

const STYLES: &str = r#"
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="22"/><w:lang w:val="en-GB"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="table" w:styleId="Ruled"><w:name w:val="Ruled"/><w:tblPr><w:tblBorders><w:insideH w:val="single" w:sz="4"/></w:tblBorders></w:tblPr><w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>
<w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Chapter"><w:name w:val="Chapter"/><w:basedOn w:val="H1"/><w:pPr><w:pageBreakBefore/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC1"><w:name w:val="toc 1"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="HTML Preformatted"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Box"><w:name w:val="Key message"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:fill="DDEEFF"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Same"><w:name w:val="Our body"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="character" w:customStyle="1" w:styleId="Table"><w:name w:val="Table"/><w:rPr><w:smallCaps/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Loop"><w:name w:val="Loop"/><w:basedOn w:val="Loop"/></w:style>
"#;

const NUMBERING: &str = r#"
<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pPr><w:ind w:left="720"/></w:pPr></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:pPr><w:ind w:left="1440"/></w:pPr></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:pPr><w:ind w:left="720"/></w:pPr></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/><w:pPr><w:ind w:left="1440"/></w:pPr></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="4"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="(%1)"/><w:pPr><w:ind w:left="720"/></w:pPr></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="(%2)"/><w:pPr><w:ind w:left="1440"/></w:pPr></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="5"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0A8;"/><w:pPr><w:ind w:left="720"/></w:pPr><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/><w:lvlText w:val="o"/><w:pPr><w:ind w:left="1440"/></w:pPr><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/></w:rPr></w:lvl></w:abstractNum>
<w:num w:numId="5"><w:abstractNumId w:val="5"/></w:num>
<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>
<w:num w:numId="4"><w:abstractNumId w:val="4"/></w:num>
<w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num>
<w:num w:numId="3"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="4"/></w:lvlOverride></w:num>
"#;

const RELATIONS: &str = r#"
<Relationship Id="s" Type="x/styles" Target="styles.xml"/>
<Relationship Id="n" Type="x/numbering" Target="numbering.xml"/>
<Relationship Id="f" Type="x/footnotes" Target="footnotes.xml"/>
<Relationship Id="e" Type="x/endnotes" Target="endnotes.xml"/>
<Relationship Id="c" Type="x/comments" Target="comments.xml"/>
<Relationship Id="ce" Type="x/commentsExtended" Target="commentsExtended.xml"/>
<Relationship Id="web" Type="x/hyperlink" Target="https://example.org/a" TargetMode="External"/>
<Relationship Id="pic" Type="x/image" Target="media/quay.png"/>
<Relationship Id="chart" Type="x/chart" Target="charts/chart1.xml"/>
<Relationship Id="smart" Type="x/diagramData" Target="diagrams/data1.xml"/>
<Relationship Id="emf" Type="x/image" Target="media/old.emf"/>
<Relationship Id="foot" Type="x/footer" Target="footer1.xml"/>
<Relationship Id="head" Type="x/header" Target="header1.xml"/>
"#;

/// As Word writes one, with less of its look.
const CHART: &str = r#"<c:chartSpace xmlns:c="x" xmlns:a="y"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Visits</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/>
<c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>2025</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache><c:pt idx="0"><c:v>Hillside, old</c:v></c:pt><c:pt idx="1"><c:v>Quay</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:pt idx="0"><c:v>4.4000000000000004</c:v></c:pt><c:pt idx="1"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>
<c:ser><c:val><c:numRef><c:numCache><c:pt idx="1"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart>
<c:catAx><c:axPos val="b"/><c:title><c:tx><c:rich><a:p><a:r><a:t>Branch</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx><c:valAx><c:axPos val="l"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#;

/// Two points, one with another under it, and what Word lays them out with.
const SMART_ART: &str = r#"<d:dataModel xmlns:d="x" xmlns:a="y"><d:ptLst><d:pt modelId="0" type="doc"/><d:pt modelId="1"><d:t><a:p><a:r><a:t>Ask</a:t></a:r></a:p></d:t></d:pt><d:pt modelId="2"><d:t><a:p><a:r><a:t>Count</a:t></a:r></a:p></d:t></d:pt><d:pt modelId="3"><d:t><a:p><a:r><a:t>Twice</a:t></a:r></a:p></d:t></d:pt><d:pt modelId="4" type="pres"/></d:ptLst>
<d:cxnLst><d:cxn modelId="5" srcId="0" destId="2" srcOrd="1"/><d:cxn modelId="6" srcId="0" destId="1" srcOrd="0"/><d:cxn modelId="7" srcId="2" destId="3" srcOrd="0"/><d:cxn modelId="8" type="presOf" srcId="1" destId="4" srcOrd="0"/></d:cxnLst></d:dataModel>"#;

/// One dark dot.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde, 0, 0, 0, 0x0c, b'I', b'D', b'A', b'T',
    0x08, 0xd7, 0x63, 0x60, 0x60, 0x60, 0, 0, 0, 4, 0, 1, 0x27, 0x34, 0x27, 0x0a, 0, 0, 0, 0, b'I',
    b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
];

fn package(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A document with `body`, and the styles, lists and pictures above.
fn document(body: &str) -> Vec<u8> {
    commented(body, "", "")
}

/// One with comments too, and what says which answer which.
fn commented(body: &str, comments: &str, answers: &str) -> Vec<u8> {
    let part = |root: &str, inside: &str| format!("<w:{root} {NAMES}>{inside}</w:{root}>");
    let main = part("document", &format!("<w:body>{body}</w:body>"));
    let notes = |kind: &str| {
        part(
            &format!("{kind}s"),
            &format!(
                r#"<w:{kind} w:type="separator" w:id="-1"><w:p/></w:{kind}><w:{kind} w:id="1"><w:p><w:r><w:{kind}Ref/></w:r>{}</w:p></w:{kind}>"#,
                t(&format!(" A {kind}."))
            ),
        )
    };
    package(&[
        (
            "_rels/.rels",
            br#"<Relationships><Relationship Id="d" Type="x/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        ("word/document.xml", main.as_bytes()),
        (
            "word/_rels/document.xml.rels",
            format!("<Relationships>{RELATIONS}</Relationships>").as_bytes(),
        ),
        ("word/styles.xml", part("styles", STYLES).as_bytes()),
        ("word/numbering.xml", part("numbering", NUMBERING).as_bytes()),
        ("word/footnotes.xml", notes("footnote").as_bytes()),
        ("word/endnotes.xml", notes("endnote").as_bytes()),
        ("word/comments.xml", part("comments", comments).as_bytes()),
        (
            "word/commentsExtended.xml",
            part("commentsEx", answers).as_bytes(),
        ),
        ("word/media/quay.png", PNG),
        ("word/charts/chart1.xml", CHART.as_bytes()),
        ("word/diagrams/data1.xml", SMART_ART.as_bytes()),
        ("word/media/old.emf", b"\x01\0\0\0 not really"),
        (
            "word/footer1.xml",
            part("ftr", r#"<w:p><w:r><w:t>Page </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>"#).as_bytes(),
        ),
        ("word/header1.xml", part("hdr", &p("", &t("For the board"))).as_bytes()),
    ])
}

fn read(bytes: &[u8]) -> Result<Imported, String> {
    let folder = Folder::new();
    folder.write("report.docx", bytes);
    import(&folder.path("report.docx"))
}

/// `file` with a title among its own details, as Word's Info page shows.
fn titled(title: &str, body: &str) -> Vec<u8> {
    let main = format!("<w:document {NAMES}><w:body>{body}</w:body></w:document>");
    let styles = format!("<w:styles {NAMES}>{STYLES}</w:styles>");
    let core = format!(
        "<cp:coreProperties xmlns:cp=\"c\" xmlns:dc=\"d\"><dc:title>{title}</dc:title></cp:coreProperties>"
    );
    package(&[
        ("word/document.xml", main.as_bytes()),
        (
            "word/_rels/document.xml.rels",
            br#"<Relationships><Relationship Id="s" Type="x/styles" Target="styles.xml"/></Relationships>"#,
        ),
        ("word/styles.xml", styles.as_bytes()),
        ("docProps/core.xml", core.as_bytes()),
    ])
}

/// Imports `body`, checks it, and gives what comes after the settings.
#[track_caller]
fn body(body: &str) -> (String, Vec<String>) {
    let imported = read(&document(body)).unwrap();
    check(&imported);
    let text = imported
        .main
        .split("\n\n")
        .skip_while(|b| b.starts_with("#set ") || b.starts_with("#import "))
        .collect::<Vec<_>>()
        .join("\n\n");
    (text.trim_end().to_string(), imported.notes)
}

fn p(style: &str, runs: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{runs}</w:p>"#)
}

fn item(list: u8, level: u8, words: &str) -> String {
    let runs = t(words);
    format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr></w:pPr>{runs}</w:p>"#
    )
}

fn t(words: &str) -> String {
    r("", words)
}

fn r(look: &str, words: &str) -> String {
    format!(r#"<w:r><w:rPr>{look}</w:rPr><w:t xml:space="preserve">{words}</w:t></w:r>"#)
}

fn field(instruction: &str, shows: &str) -> String {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    format!(
        "{}<w:r><w:instrText> {instruction} </w:instrText></w:r>{}{shows}{}",
        mark("begin"),
        mark("separate"),
        mark("end")
    )
}

fn picture(id: &str, alt: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="1800000" cy="900000"/><wp:docPr id="1" name="Picture 1" descr="{alt}"/><a:graphic><a:blip r:embed="{id}"/></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

fn row(cells: &[&str]) -> String {
    let cells: String = cells
        .iter()
        .map(|c| match c.strip_prefix('<') {
            Some(_) => format!("<w:tc>{c}</w:tc>"),
            None => format!("<w:tc>{}</w:tc>", p("Normal", &t(c))),
        })
        .collect();
    format!("<w:tr>{cells}</w:tr>")
}

#[test]
fn a_report_keeps_its_styles_tables_and_pictures() {
    let imported = read(include_bytes!("word/harbour.docx")).unwrap();
    check(&imported);
    if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/word/harbour.typ");
        std::fs::write(path, &imported.main).unwrap();
    }
    assert_eq!(imported.main, include_str!("word/harbour.typ"));
    let own = styles(&imported);
    assert!(own.contains("#let key-message(body) = block(width: 100%, text(weight: \"bold\", fill: rgb(\"#1f4e79\"), body))\n"), "{own}");
    assert!(
        own.contains("#let term(body) = text(style: \"italic\", fill: rgb(\"#a02020\"), body)\n"),
        "{own}"
    );
    let files: Vec<&str> = imported.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(files, ["assets/image1.png", "quoin-styles.typ"]);
    assert_eq!(imported.notes, Vec::<String>::new());
}

#[test]
fn marks_join_and_split() {
    let (text, notes) = body(&p(
        "Normal",
        &[
            t("Plain "),
            r("<w:b/>", "bold "),
            r("<w:b/><w:i/>", "both"),
            t(" H"),
            r(r#"<w:vertAlign w:val="subscript"/>"#, "2"),
            t("O "),
            r(r#"<w:u w:val="single"/>"#, "under"),
            r(r#"<w:b w:val="0"/><w:u w:val="none"/>"#, " none "),
            r(r#"<w:color w:val="C00000"/>"#, "red"),
            r(r#"<w:color w:val="000000"/>"#, " black "),
            r(r#"<w:rFonts w:ascii="Consolas"/>"#, "let x"),
            r("<w:vanish/>", "secret"),
        ]
        .concat(),
    ));
    assert_eq!(
        text,
        "Plain *bold _both_* H#sub[2]O #underline[under] none #text(fill: rgb(\"#c00000\"))[red] black `let x`"
    );
    assert_eq!(notes, ["Hidden text was left out."]);
}

#[test]
fn headings_go_under_the_title() {
    let (text, _) = body(
        &[
            p("Title", &t("Harbour review")),
            p("H1", &r("<w:b/>", "Findings")),
            p("H2", &t("Bollards")),
            r#"<w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>Next steps</w:t></w:r></w:p>"#.into(),
            p("Normal", ""),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "#title[Harbour review]\n\n= Findings\n\n== Bollards\n\n= Next steps"
    );
    let (text, _) = body(&p("H1", &t("Findings")));
    assert_eq!(text, "= Findings");
    // Numbers typed by hand are Typst's to write, when they are all right.
    let numbered = |last: &str| {
        let body = [
            p("H1", &t("1. Findings")),
            p("H2", &[r("<w:b/>", "1.1"), t(" Bollards")].concat()),
            p("H1", &t(last)),
        ];
        read(&document(&body.concat())).unwrap().main
    };
    let main = numbered("2. Next steps");
    assert!(main.contains("#set heading(numbering:"), "{main}");
    assert!(
        main.contains("= Findings\n\n== Bollards\n\n= Next steps"),
        "{main}"
    );
    let main = numbered("4. Next steps");
    assert!(main.contains(r"= 1\. Findings"), "{main}");
}

#[test]
fn headings_that_start_a_page_say_so_once() {
    let words = p("", &t("Words."));
    let chapter = |name: &str| p("Chapter", &t(name)) + &words;
    let read = |body: &str| {
        let imported = read(&document(body)).unwrap();
        check(&imported);
        imported.main
    };
    let all = read(&(chapter("One") + &chapter("Two")));
    assert!(all.contains(quoin_source::CHAPTERS), "{all}");
    assert!(
        all.ends_with("= One\n\nWords.\n\n= Two\n\nWords.\n"),
        "{all}"
    );
    // One that runs on has the others say it themselves.
    let some = read(&(chapter("One") + &chapter("Two") + &p("H1", &t("Three")) + &words));
    assert!(!some.contains(quoin_source::CHAPTERS), "{some}");
    assert!(some.contains("Words.\n\n#pagebreak()\n\n= Two\n"), "{some}");
    assert!(some.contains("Words.\n\n= Three\n"), "{some}");
}

#[test]
fn own_styles_become_functions() {
    let imported = read(&document(
        &[
            p("Box", &t("Fix the bollards.")),
            p("Same", &t("As ever.")),
            p("Loop", &t("Round.")),
            p(
                "Normal",
                &[t("A "), r(r#"<w:rStyle w:val="Table"/>"#, "term")].concat(),
            ),
        ]
        .concat(),
    ))
    .unwrap();
    check(&imported);
    let own = styles(&imported);
    for has in [
        "#let key-message(body) = block(width: 100%, inset: 8pt, fill: rgb(\"#ddeeff\"), text(size: 14pt, weight: \"bold\", body))",
        "#let style-table(body) = smallcaps(body)",
    ] {
        assert!(own.contains(has), "{has}\n{own}");
    }
    let has = "\n#key-message[Fix the bollards.]\n\nAs ever.\n\nRound.\n\nA #style-table[term]\n";
    assert!(imported.main.contains(has), "{}", imported.main);
}

#[test]
fn lists_nest_and_go_on() {
    let indented =
        r#"<w:p><w:pPr><w:ind w:left="720"/></w:pPr><w:r><w:t>More on it.</w:t></w:r></w:p>"#;
    let (text, _) = body(
        &[
            item(1, 0, "one"),
            item(2, 1, "dot"),
            item(1, 0, "two"),
            indented.into(),
            p("Normal", &t("Between.")),
            item(1, 0, "three"),
            item(3, 0, "four"),
            item(3, 0, "five"),
            p("Normal", &t("Last.")),
            item(2, 0, "a"),
            item(2, 1, "b"),
            item(2, 0, "c"),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "+ one\n  - dot\n+ two\n\n  More on it.\n\nBetween.\n\n3. three\n+ four\n+ five\n\nLast.\n\n- a\n  - b\n- c"
    );
}

/// A paragraph set in this far that starts with one of Word's boxes to tick.
fn boxed(indent: u32, checked: u8, words: &str) -> String {
    let sign = if checked == 1 { "☒" } else { "☐" };
    let look = r#"<w:rFonts w:ascii="MS Gothic" w:hint="eastAsia"/>"#;
    format!(
        r#"<w:p><w:pPr><w:ind w:left="{indent}" w:hanging="360"/></w:pPr><w:sdt><w:sdtPr><w:id w:val="4"/><w14:checkbox xmlns:w14="w14"><w14:checked w14:val="{checked}"/></w14:checkbox></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>{}</w:p>"#,
        r(look, sign),
        t(words),
    )
}

#[test]
fn boxes_to_tick_make_a_list_to_tick_off() {
    let (text, notes) = body(
        &[
            boxed(360, 0, " Buy milk"),
            boxed(720, 1, "\tNested"),
            boxed(360, 1, " Mince pies"),
            p("Normal", &t("Between.")),
            item(5, 0, "By its bullet"),
            item(5, 1, "Round"),
            p("Normal", &t("Last.")),
            p("Normal", &t("☑ Typed, "))
                .replace("</w:p>", &format!("{}</w:p>", r("<w:b/>", "bold"))),
        ]
        .concat(),
    );
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(
        text,
        "- ☐ Buy milk\n  - ☑ Nested\n- ☑ Mince pies\n\nBetween.\n\n- ☐ By its bullet\n  - Round\n\nLast.\n\n- ☑ Typed, *bold*"
    );
}

#[test]
fn answers_to_tick_stay_in_their_line() {
    let old = r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:checkBox><w:default w:val="1"/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
    let (text, _) = body(
        &[
            boxed(0, 0, " Yes ☐ No"),
            p("Normal", &[t("Agreed: "), old.into(), t(" yes")].concat()),
            item(1, 0, "☐ one"),
            row(&["☐ Yes", "b"]).replace("<w:tr>", "<w:tbl><w:tr>") + "</w:tbl>",
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "☐ Yes ☐ No\n\nAgreed: ☒ yes\n\n+ ☐ one\n\n#table(\n  columns: 2,\n  [☐ Yes], [b],\n)"
    );
}

#[test]
fn lists_keep_their_letters() {
    let (text, _) = body(
        &[
            item(1, 0, "one"),
            p("Normal", &t("Between.")),
            item(4, 0, "first"),
            item(4, 1, "inner"),
            item(4, 0, "second"),
            p("Normal", &t("Between.")),
            item(4, 0, "third"),
            item(1, 0, "two"),
            item(1, 1, "letter"),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "+ one\n\nBetween.\n\n#set enum(numbering: \"(a.I)\")\n\n+ first\n  + inner\n+ second\n\nBetween.\n\n3. third\n\n#set enum(numbering: \"1.a.\")\n\n2. two\n  + letter"
    );
}

#[test]
fn links_and_fields() {
    let (text, notes) = body(
        &[
            format!(
                r#"<w:p><w:bookmarkStart w:id="1" w:name="found"/>{}</w:p>"#,
                t("Not a heading")
            ),
            // Bookmarks may stand between paragraphs too.
            format!(
                r#"<w:bookmarkStart w:id="3" w:name="between"/>{}<w:bookmarkEnd w:id="3"/>"#,
                p("H1", &t("What we found"))
            ),
            p(
                "Normal",
                &[
                    format!(
                        r#"<w:hyperlink r:id="web">{}</w:hyperlink>"#,
                        r(
                            r#"<w:color w:val="0563C1"/><w:u w:val="single"/>"#,
                            "a site"
                        )
                    ),
                    t(", "),
                    field(
                        r#"HYPERLINK "https://example.org/b" \o "tip""#,
                        &t("another"),
                    ),
                    t(", "),
                    format!(
                        r#"<w:hyperlink w:anchor="between">{}</w:hyperlink>"#,
                        t("below")
                    ),
                    t(", "),
                    field(r#"REF gone \h"#, &t("nowhere")),
                    t(" on "),
                    field(r#"DATE \@ "d MMMM""#, &t("3 May")),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    assert!(text.contains("= What we found <what-we-found>"), "{text}");
    assert!(
        text.ends_with("#link(\"https://example.org/a\")[a site], #link(\"https://example.org/b\")[another], #link(<what-we-found>)[below], nowhere on 3 May"),
        "{text}"
    );
    assert_eq!(notes.len(), 2, "{notes:?}");
}

#[test]
fn a_table_of_contents_is_typsts_to_make() {
    let start = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC \o "1-3" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#;
    let end = r#"<w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let (text, _) = body(
        &[
            p("TOC1", &format!("{start}{}", t("Findings 3"))),
            p("Normal", &t("Next steps 4")),
            end.into(),
            p("H1", &t("Findings")),
        ]
        .concat(),
    );
    assert_eq!(text, "#outline()\n\n= Findings");
}

/// Typst lists every heading unless it is told where to stop.
#[test]
fn contents_go_as_deep_as_they_went() {
    let contents = |field: &str| {
        let line = format!(
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>TOC </w:instrText></w:r><w:r><w:instrText>{field}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
            t("One 1")
        );
        let (text, _) = body(&[line, p("H1", &t("One")), p("H2", &t("Two"))].concat());
        text.split("\n\n").next().unwrap().to_string()
    };
    assert_eq!(contents(r#"\o "1-1" \h"#), "#outline(depth: 1)");
    assert_eq!(contents(r#"\o "1-2" \h"#), "#outline()");
    assert_eq!(contents(r#"\t "One,1""#), "#outline()");
}

#[test]
fn words_in_another_language_say_so_and_stray_tags_do_not() {
    let of = |tag: &str, words: &str| r(&format!(r#"<w:lang w:val="{tag}"/>"#), words);
    let long =
        "The town had a market on most days of the week, and a ferry over to the other side. ";
    let (text, _) = body(&p(
        "Normal",
        &[
            t(long),
            of("cy-GB", "Croeso cynnes"),
            t(" and "),
            of("en-US", "color"),
            t(" and "),
            // Typed with a French keyboard on, not in French.
            of("fr-FR", "then the boats"),
            of("de-DE", " 12 "),
        ]
        .concat(),
    ));
    let made = format!("{long}#text(lang: \"cy\")[Croeso cynnes] and color and then the boats 12");
    assert_eq!(text.trim(), made);
    // All of a text is in a language only where the document says it is.
    let (text, _) = body(&p("Normal", &of("fr-FR", "Bonjour tout le monde")));
    assert_eq!(text.trim(), "Bonjour tout le monde");
}

#[test]
fn lines_across_the_page_are_kept() {
    let border = |sides: &str| {
        let sides: String = (sides.split(' '))
            .map(|s| format!(r#"<w:{s} w:val="single" w:sz="6"/>"#))
            .collect();
        format!("<w:pPr><w:pBdr>{sides}</w:pBdr></w:pPr>")
    };
    let (top, bottom, all) = (
        border("top"),
        border("bottom"),
        border("top left bottom right"),
    );
    let shape = r#"<w:r><w:pict><v:rect style="width:0;height:1.5pt" o:hr="t" xmlns:o="urn:schemas-microsoft-com:office:office"/></w:pict></w:r>"#;
    let (text, notes) = body(
        &[
            p("Normal", &t("One")),
            format!("<w:p>{shape}</w:p>"),
            // What Word makes of three dashes.
            format!("<w:p>{bottom}{}</w:p>", t("Two")),
            // These two share one line.
            format!("<w:p>{bottom}{}</w:p>", t("Three")),
            format!("<w:p>{bottom}{}</w:p>", t("Four")),
            p("Normal", &t("Five")),
            format!("<w:p>{bottom}</w:p>"),
            format!("<w:p>{all}{}</w:p>", t("Six")),
            format!("<w:p>{top}{}</w:p>", t("Seven")),
            format!("<w:p>{top}{}</w:p>", t("Eight")),
        ]
        .concat(),
    );
    let line = "#line(length: 100%)";
    assert_eq!(
        text,
        [
            "One",
            line,
            "Two\n\nThree\n\nFour",
            line,
            "Five",
            line,
            "#boxed[Six]",
            line,
            "Seven\n\nEight"
        ]
        .join("\n\n")
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn an_index_is_made_again_from_the_words_marked_for_it() {
    let mark = |field: &str| {
        format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> XE {field} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        )
    };
    // Word may hide its marks, as other hidden text is.
    let hidden = |xml: String| xml.replace("<w:r>", "<w:r><w:rPr><w:vanish/></w:rPr>");
    let start = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> INDEX \e "," \c "3" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#;
    let end = r#"<w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let marked = [
        t("The wall"),
        mark(r#""harbour:walls: north""#),
        t(" and the "),
        // Sends the reader elsewhere, so it is on no page.
        mark(r#""quay" \t "See harbour""#),
        t("clock"),
        hidden(mark(r#""clock \: \"old\"" \b"#)),
        hidden(field("SEQ Figure", &t("4"))),
        t("."),
    ]
    .concat();
    let list = [
        p("Normal", &format!("{start}{}", t("clock: \"old\", 1"))),
        p("Normal", &t("harbour")),
        end.into(),
    ]
    .concat();
    let imported = read(&document(&format!("{}{list}", p("Normal", &marked)))).unwrap();
    check(&imported);
    assert_eq!(imported.notes, ["Hidden text was left out."]);
    assert!(
        imported.main.ends_with(
            "#import \"/quoin-index.typ\": index-mark, index-list\n\n\
             The wall#index-mark(\"walls, north\", under: \"harbour\") and the clock#index-mark(\"clock : \\\"old\\\"\").\n\n\
             #index-list(title: none, columns: 3)\n"
        ),
        "{}",
        imported.main
    );
    // Words that share a line with it stay.
    let (text, _) = body(
        &[
            p("Normal", &marked),
            p(
                "Normal",
                &format!("{}{start}{}", t("Before."), t("clock, 1")),
            ),
            p(
                "Normal",
                &format!(
                    "{}{}",
                    t("quay, 2"),
                    r#"<w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>After.</w:t></w:r>"#
                ),
            ),
        ]
        .concat(),
    );
    assert!(
        text.ends_with("Before.\n\n#index-list(title: none, columns: 3)\n\nAfter."),
        "{text}"
    );
    // One with nothing to make it from is kept as it reads.
    let (text, _) = body(&list);
    assert_eq!(text, "clock: \"old\", 1\n\nharbour");
}

#[test]
fn captions_join_their_pictures_and_tables() {
    let number = |name: &str, mark: &str| {
        format!(
            r#"<w:bookmarkStart w:id="1" w:name="{mark}"/>{}{}<w:bookmarkEnd w:id="1"/>"#,
            t(&format!("{name} ")),
            field(&format!("SEQ {name} \\* ARABIC"), &t("1"))
        )
    };
    let table = format!("<w:tbl>{}</w:tbl>", row(&["a", "b"]));
    let (text, notes) = body(
        &[
            p("Normal", &picture("pic", "The quay")),
            p(
                "Caption",
                &format!("{}{}", number("Figure", "f1"), t(": Low tide")),
            ),
            p(
                "Caption",
                &format!("{}{}", number("Table", "t1"), t(" – Berths")),
            ),
            table,
            p(
                "Normal",
                &[
                    field("REF f1 \\h", &t("Figure 1")),
                    t(" and "),
                    field("REF t1 \\h", &t("Table 1")),
                ]
                .concat(),
            ),
            p("Caption", &t("On its own")),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "#figure(\n  image(\"assets/quay.png\", alt: \"The quay\", width: 5cm),\n  caption: [Low tide],\n) <fig-low-tide>\n\n#figure(\n  table(\n    columns: 2,\n    [a], [b],\n  ),\n  caption: [Berths],\n) <fig-berths>\n\n#ref(<fig-low-tide>) and #ref(<fig-berths>)\n\n_On its own_"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn pictures_between_steps_are_in_them() {
    // #420. Word counts on past a picture, whether it is under the words in the
    // same paragraph or in one of its own.
    let set_in = r#"<w:pPr><w:ind w:left="720"/></w:pPr>"#;
    let shown = |settings: &str| format!("<w:p>{settings}{}</w:p>", picture("pic", "The quay"));
    let under = format!("<w:r><w:br/></w:r>{}</w:p>", picture("pic", "The quay"));
    let caption = p(
        "Caption",
        &[t("Figure "), field("SEQ Figure", &t("1")), t(": Tide")].concat(),
    );
    let (text, notes) = body(
        &[
            item(1, 0, "Open").replace("</w:p>", &under),
            item(1, 0, "Choose"),
            shown(""),
            caption,
            item(1, 0, "Pay"),
            shown(set_in),
            p("Normal", &t("Done.")),
            item(2, 0, "Boat"),
            shown(""),
            item(2, 0, "Sail"),
        ]
        .concat(),
    );
    let image = "image(\"assets/quay.png\", alt: \"The quay\", width: 5cm)";
    assert_eq!(
        text,
        format!(
            "+ Open\n\n  #{image}\n+ Choose\n\n  #figure(\n    {image},\n    caption: [Tide],\n  )\n+ Pay\n\n  #{image}\n\nDone.\n\n- Boat\n\n#{image}\n\n- Sail"
        )
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_box_of_one_cell_is_no_table() {
    let boxed = |settings: &str, inside: &str| {
        format!("<w:tbl><w:tblPr>{settings}</w:tblPr><w:tr><w:tc>{inside}</w:tc></w:tr></w:tbl>")
    };
    let grid = r#"<w:tblStyle w:val="TableGrid"/>"#;
    let lines = r#"<w:tblBorders><w:top w:val="single" w:sz="4"/></w:tblBorders>"#;
    let nothing = r#"<w:tblBorders><w:top w:val="nil"/><w:left w:val="none"/></w:tblBorders>"#;
    let points = [p("Normal", &t("Bring:")), item(1, 0, "boots")].concat();
    let headed = [p("H1", &t("Summary")), p("Normal", &t("All is well."))].concat();
    // With no lines, or with a heading that belongs in the contents.
    for (settings, inside, expected) in [
        ("", &points, "Bring:\n\n+ boots"),
        (nothing, &points, "Bring:\n\n+ boots"),
        (grid, &headed, "= Summary\n\nAll is well."),
    ] {
        let (text, notes) = body(&boxed(settings, inside));
        assert_eq!(text, expected);
        assert!(notes[0].contains("without the box"), "{notes:?}");
    }
    let (text, notes) = body(&boxed(lines, &points));
    assert!(text.starts_with("#table("), "{text}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn table_cells_merge() {
    let cell = |settings: &str, words: &str| {
        format!("<w:tcPr>{settings}</w:tcPr>{}", p("Normal", &t(words)))
    };
    let heading = format!(
        "<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
        cell(r#"<w:gridSpan w:val="2"/>"#, "Berth"),
        cell("", "Loose")
    );
    let (text, _) = body(&format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/><w:gridCol w:w="2500"/></w:tblGrid>{heading}{}{}{}</w:tbl>"#,
        row(&[&cell(r#"<w:vMerge w:val="restart"/>"#, "North"), "1", "2"]),
        row(&[
            &cell("<w:vMerge/>", ""),
            "3",
            &format!("{}{}", p("Normal", &t("4")), item(2, 0, "dot"))
        ]),
        row(&[r#"<w:p><w:r><w:br w:type="page"/><w:t>short</w:t></w:r></w:p>"#]),
    ));
    assert_eq!(
        text,
        "#table(\n  columns: (1fr, 1fr, 2.5fr),\n  table.header(table.cell(colspan: 2)[Berth], [Loose]),\n  table.cell(rowspan: 2)[North], [1], [2],\n  [3], [\n    4\n\n    - dot\n  ],\n  [short], [], [],\n)"
    );
}

#[test]
fn words_on_their_side_stay_so() {
    // #542. The row is high for them, not for an answer in the empty cell.
    let turned = |way: &str, words: &str| {
        let tall = format!(r#"<w:tcPr><w:textDirection w:val="{way}"/></w:tcPr>"#);
        format!("<w:tc>{tall}{}</w:tc>", p("Normal", &t(words)))
    };
    let (text, _) = body(&format!(
        r#"<w:tbl><w:tr><w:trPr><w:trHeight w:val="1600"/></w:trPr><w:tc>{}</w:tc>{}{}</w:tr>{}</w:tbl>"#,
        p("Normal", ""),
        turned("btLr", "Likely"),
        turned("tbRl", "Rating"),
        row(&["Fire", "5", "10"]),
    ));
    assert_eq!(
        text,
        "#table(\n  columns: 3,\n  [], [#rotate(-90deg, reflow: true)[Likely]], [#rotate(90deg, reflow: true)[Rating]],\n  [Fire], [5], [10],\n)"
    );
}

#[test]
fn a_column_at_the_right_says_so_once() {
    let right = |words: &str| {
        let words = if words.is_empty() { words } else { &t(words) };
        format!(r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr>{words}</w:p>"#)
    };
    let left = |words: &str| p("Normal", &t(words));
    let heading = format!(
        "<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc>{}</w:tc><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
        left("Item"),
        left("Quantity"),
        right("Amount")
    );
    let (text, _) = body(&format!(
        "<w:tbl>{heading}{}{}</w:tbl>",
        row(&[&left("Rope"), &right("3"), &right("£6")]),
        // The empty cell in it is no reason for each to say it.
        row(&[&left("Total"), &p("Normal", ""), &right("£6")]),
    ));
    assert_eq!(
        text,
        "#table(\n  columns: 3,\n  align: (auto, right, right),\n  table.header[Item][Quantity][Amount],\n  [Rope], [3], [£6],\n  [Total], [], [£6],\n)"
    );
}

#[test]
fn tables_keep_their_lines_and_colours() {
    let line = |side: &str, val: &str| format!(r#"<w:{side} w:val="{val}" w:sz="4"/>"#);
    let whole = |sides: &[&str]| {
        let lines: String = sides.iter().map(|s| line(s, "single")).collect();
        format!("<w:tblPr><w:tblBorders>{lines}</w:tblBorders></w:tblPr>")
    };
    let cell = |settings: &str, words: &str| {
        format!("<w:tcPr>{settings}</w:tcPr>{}", p("Normal", &t(words)))
    };
    let under = format!("<w:tcBorders>{}</w:tcBorders>", line("bottom", "single"));
    let behind = |fill: &str| format!(r#"<w:shd w:val="clear" w:fill="{fill}"/>"#);
    let plain = [row(&["a", "b"]), row(&["c", "d"]), row(&["e", "f"])].concat();
    let table = |settings: &str, rows: &str| {
        let (text, _) = body(&format!("<w:tbl>{settings}{rows}</w:tbl>"));
        let text = text.strip_prefix("#table(\n  columns: 2,\n  ").unwrap();
        text.strip_suffix(",\n)").unwrap().to_string()
    };
    let words = "[a], [b],\n  [c], [d],\n  [e], [f]";
    let all = ["top", "left", "bottom", "right", "insideH", "insideV"];
    assert_eq!(table(&whole(&all), &plain), words);
    assert_eq!(
        table(&whole(&["top", "bottom", "insideH"]), &plain),
        format!("stroke: (x: none, y: 0.5pt),\n  {words}")
    );
    assert_eq!(
        table(&whole(&[]), &plain),
        format!("stroke: none,\n  {words}")
    );
    // A style that Word does not have in the file says nothing.
    let unknown = r#"<w:tblPr><w:tblStyle w:val="Grid"/></w:tblPr>"#;
    assert_eq!(table(unknown, &plain), words);

    let top = [
        row(&[&cell(&under, "a"), &cell(&under, "b")]),
        row(&["c", "d"]),
        row(&["e", "f"]),
    ];
    assert_eq!(
        table(&whole(&[]), &top.concat()),
        format!("stroke: (_, y) => if y == 0 {{ (bottom: 0.5pt) }},\n  {words}")
    );
    // A place to sign has a line where the name goes.
    let sign = row(&["Signed", &cell(&under, "")]) + &row(&["Name", &cell(&under, "")]);
    let (text, _) = body(&format!("<w:tbl>{}{sign}</w:tbl>", whole(&[])));
    let signing = "#table(\n  columns: (auto, 1fr),\n  align: left + bottom,\n  stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },\n  [Signed], [],\n  [Name], [],\n)";
    assert_eq!(text, signing);
    // What a table says of its own lines goes over the design it has.
    let none: String = all.iter().map(|s| line(s, "nil")).collect();
    let styled = format!(
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="Ruled"/><w:tblBorders>{none}</w:tblBorders></w:tblPr>{sign}</w:tbl>"#
    );
    assert_eq!(body(&styled).0, signing);

    let grey = |words: &str, fill: &str| cell(&behind(fill), words);
    let rows = [
        row(&[&grey("a", "D9D9D9"), &grey("b", "D9D9D9")]),
        row(&["c", &grey("d", "FFFFFF")]),
        row(&[&grey("e", "F2F2F2"), &grey("f", "F2F2F2")]),
    ];
    assert_eq!(
        table(&whole(&all), &rows.concat()),
        format!(
            "fill: (_, y) => if y == 0 {{ luma(225) }} else if calc.even(y) {{ luma(242) }},\n  {words}"
        )
    );
    // Words with no colour of their own are white on a dark cell, in Word.
    let red = format!(
        "<w:tcPr>{}</w:tcPr>{}",
        behind("1F3864"),
        p(
            "Normal",
            &(t("a ") + &r(r#"<w:color w:val="FF8800"/>"#, "b"))
        )
    );
    let rows = row(&[&red, &grey("c", "FFF2CC")]);
    assert_eq!(
        table(&whole(&all), &rows),
        "table.cell(fill: rgb(\"#1f3864\"))[a #text(fill: rgb(\"#ff8800\"))[b]], table.cell(fill: rgb(\"#fff2cc\"))[c]"
    );
}

#[test]
fn equations() {
    let half =
        "<m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>";
    let sum = r#"<m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:e></m:nary>"#;
    let run =
        |settings: &str, t: &str| format!("<m:r><m:rPr>{settings}</m:rPr><m:t>{t}</m:t></m:r>");
    let side = |s: &str| format!(r#"<m:mc><m:mcPr><m:mcJc m:val="{s}"/></m:mcPr></m:mc>"#);
    let cell = |t: &str| format!("<m:e>{}</m:e>", run("", t));
    let lined_up = [
        "<m:m><m:mPr><m:mcs>",
        &side("right"),
        &side("left"),
        "</m:mcs></m:mPr><m:mr>",
        &cell("a"),
        &cell("=b"),
        "</m:mr><m:mr>",
        &cell(""),
        &cell("=c"),
        "</m:mr></m:m>",
    ]
    .concat();
    let upright = r#"<m:sty m:val="p"/>"#;
    let letters = [
        run(upright, "sin"),
        run(r#"<m:sty m:val="b"/>"#, "X"),
        run(upright, "O"),
        run(upright, "LS"),
        run("", " "),
        run(upright, "d"),
        run(r#"<m:scr m:val="double-struck"/>"#, "R"),
        run("", "1,000"),
    ]
    .concat();
    let alone = |m: &str| {
        p(
            "Normal",
            &format!("<m:oMathPara><m:oMath>{m}</m:oMath></m:oMathPara>"),
        )
    };
    let inline = format!("{}<m:oMath>{half}</m:oMath>{}", t("Just "), t(" of it."));
    let (text, _) = body(
        &[
            p("Normal", &inline),
            alone(sum),
            alone(&lined_up),
            alone(&letters),
        ]
        .concat(),
    );
    assert_eq!(
        text.split("\n\n").collect::<Vec<_>>(),
        [
            "Just $frac(1, 2)$ of it.",
            "$ sum_(i = 1)^n x^2 $",
            "$ a & = b \\ & = c $",
            "$ sin bold(upright(X)) op(\"OLS\") upright(d) bb(R) \"1,000\" $",
        ]
    );
}

#[test]
fn numbers_beside_equations_are_typsts_to_write() {
    let maths = |m: &str| format!("<m:oMath><m:r><m:t>{m}</m:t></m:r></m:oMath>");
    let shown = |m: &str| {
        p(
            "Normal",
            &format!("<m:oMathPara>{}</m:oMathPara>", maths(m)),
        )
    };
    let mark = |name: &str| format!(r#"<w:bookmarkStart w:id="1" w:name="{name}"/>"#);
    // As Word writes "a=b#(1)".
    let words_own = p(
        "Normal",
        "<m:oMathPara><m:oMath><m:eqArr><m:eqArrPr><m:maxDist m:val=\"1\"/></m:eqArrPr><m:e><m:r><m:t>a=b#</m:t></m:r><m:d><m:e><m:r><m:t>1</m:t></m:r></m:e></m:d></m:e></m:eqArr></m:oMath></m:oMathPara>",
    );
    let after_a_tab = p(
        "Normal",
        &format!(
            "{}<w:r><w:tab/></w:r>{}<w:r><w:tab/><w:t>(</w:t></w:r>{}{}",
            mark("two"),
            maths("c"),
            field("SEQ Equation", &t("2")),
            t(")")
        ),
    );
    let beside = |m: &str, number: &str| {
        let (left, right) = (
            shown(m),
            p("Normal", &format!("{}{}", mark("three"), t(number))),
        );
        row(&["", &left, &right])
    };
    let links = p(
        "Normal",
        &[
            field("REF two \\h", &t("(2)")),
            t(", "),
            field("REF three \\h", &t("Equation 3")),
            t(", "),
            field("REF three \\h", &t("that one")),
        ]
        .concat(),
    );
    let table = format!("<w:tbl>{}</w:tbl>", beside("d", "(3)"));
    let numbered = [words_own, after_a_tab, table, links].concat();
    let (text, notes) = body(&numbered);
    assert_eq!(
        text,
        "$ a = b $\n\n$ c $ <equation-2>\n\n$ d $ <equation-3>\n\n\
         (#ref(<equation-2>, supplement: none)), #ref(<equation-3>), #link(<equation-3>)[that one]"
    );
    assert!(notes.is_empty(), "{notes:?}");

    // One with no number among them has none here.
    let (text, _) = body(&format!("{}{numbered}", shown("z")));
    assert!(
        text.starts_with("$ z $\n\n$ a = b $ <equation>\n\n$ c $ <equation-2>"),
        "{text}"
    );

    // Words and equations that are not one with its number stay as they are.
    let (text, _) = body(
        &[
            p("Normal", &format!("{}{}", maths("x"), t(" is large (2)"))),
            format!("<w:tbl>{}</w:tbl>", beside("d", "3")),
        ]
        .concat(),
    );
    assert!(text.starts_with("$x$ is large (2)\n\n#table("), "{text}");
}

#[test]
fn numbered_equations_lose_nothing() {
    let run =
        |settings: &str, t: &str| format!("<m:r><m:rPr>{settings}</m:rPr><m:t>{t}</m:t></m:r>");
    let array = |inside: &str| {
        format!(
            "<m:eqArr><m:eqArrPr><m:maxDist m:val=\"1\"/></m:eqArrPr><m:e>{inside}</m:e></m:eqArr>"
        )
    };
    let shown = |inside: &str| format!("<m:oMathPara><m:oMath>{inside}</m:oMath></m:oMathPara>");
    let (sharp, number) = (run("", "#"), run("", "(1)"));
    let upright = r#"<m:sty m:val="p"/>"#;
    let speed: String = "speed"
        .chars()
        .map(|c| run(upright, &c.to_string()))
        .collect();
    let mark = r#"<w:bookmarkStart w:id="1" w:name="odd"/>"#;
    let note = r#"<w:r><w:footnoteReference w:id="1"/></w:r>"#;
    let inline = |m: &str| format!("<m:oMath>{}</m:oMath>", run("", m));

    let (text, _) = body(
        &[
            p(
                "Normal",
                &shown(&array(&[&*speed, &run("", "=v"), &sharp, &number].concat())),
            ),
            p(
                "Normal",
                &shown(&array(
                    &[&*sharp, &run("", "S=3"), &sharp, &number].concat(),
                )),
            ),
            // Its own "#", and no number.
            p(
                "Normal",
                &shown(&array(&[&*sharp, &run("", "S=4")].concat())),
            ),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "$ op(\"speed\") = v $ <equation>\n\n$ \\# S = 3 $ <equation-2>\n\n$ \\# S = 4 $"
    );

    // A footnote beside the number stays, and so the line does.
    let (text, _) = body(&p("Normal", &format!("{}{}{note}", inline("x"), t(" (1)"))));
    assert_eq!(text, "$x$ (1)#footnote[A footnote.]");

    // One among words has no number, and one that words point to gets none.
    let (text, notes) = body(
        &[
            p("Normal", &format!("{}{}", t("So "), shown(&run("", "a")))),
            p("Normal", &format!("{mark}{}", shown(&run("", "b")))),
            p("Normal", &format!("{}{}", inline("c"), t(" (1)"))),
            p(
                "Normal",
                &format!(
                    r#"See <w:hyperlink w:anchor="odd">{}</w:hyperlink>"#,
                    t("the one above")
                ),
            ),
        ]
        .concat(),
    );
    assert!(
        text.contains("$ b $\n\n$ c $ <equation-2>\n\nthe one above"),
        "{text}"
    );
    assert_eq!(notes.len(), 1, "{notes:?}");

    // Arrays without end are cut off, not followed.
    let deep = (0..5000).fold(run("", "x#(1)"), |inside, _| {
        format!("<m:eqArr><m:eqArrPr><m:maxDist m:val=\"1\"/></m:eqArrPr><m:e>{inside}<m:r><m:t>#1</m:t></m:r></m:e></m:eqArr>")
    });
    let _ = read(&document(&p("Normal", &shown(&deep))));
}

#[test]
fn words_in_a_table_are_not_the_table() {
    let cell = format!(
        r#"<w:p><w:bookmarkStart w:id="1" w:name="year"/>{}</w:p>"#,
        t("2024")
    );
    let table = |caption: &str| {
        format!(
            "{}<w:tbl>{}</w:tbl>",
            p(
                "Caption",
                &format!(
                    "{}{}{}",
                    t("Table "),
                    field("SEQ Table", &t("1")),
                    t(caption)
                )
            ),
            row(&[&cell, "b"])
        )
    };
    let (text, _) = body(
        &[
            table(": Berths"),
            p(
                "Normal",
                &[
                    field("REF year", &t("2024")),
                    t(", "),
                    field("REF year", &t("Table 1")),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    assert!(
        text.ends_with(") <fig-berths>\n\n#link(<fig-berths>)[2024], #ref(<fig-berths>)"),
        "{text}"
    );
}

#[test]
fn the_title_is_found_by_its_words() {
    let start = |title: &str, body: &str| {
        let imported = read(&titled(title, body)).unwrap();
        check(&imported);
        imported.main
    };
    let centred = |words: &str| {
        format!(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>{}</w:p>"#,
            r("<w:b/>", words)
        )
    };
    let body = [centred("Harbours in  winter"), p("H1", &t("What we found"))].concat();
    let text = start("Harbours in Winter", &body);
    assert!(
        text.contains("document(title: \"Harbours in winter\""),
        "{text}"
    );
    assert!(
        text.contains("\n#title[Harbours in winter]\n\n= What we found"),
        "{text}"
    );
    // With none there, the first heading is the best guess.
    let text = start("", &body);
    assert!(text.contains("document(title: \"What we found\""), "{text}");
    // Words that are not the title stay words, and the settings have the
    // file's own.
    let text = start("Winter report", &body);
    assert!(text.contains("document(title: \"Winter report\""), "{text}");
    assert!(!text.contains("#title["), "{text}");
}

#[test]
fn numbers_typed_before_headings_are_typsts_to_write() {
    let with = |body: &str| read(&document(body)).unwrap().main;
    let link = |to: &str, words: &str| {
        format!(r#"<w:hyperlink w:anchor="{to}">{}</w:hyperlink>"#, t(words))
    };
    let mark = |name: &str| format!(r#"<w:bookmarkStart w:id="1" w:name="{name}"/>"#);
    let most = [
        p("H1", &t("Summary")),
        p("H1", &t("1 What we found")),
        p(
            "H2",
            &format!(
                "{}{}{}",
                mark("walls"),
                t("1.1"),
                r("<w:i/>", "\u{a0}Walls")
            ),
        ),
        p("H1", &t("2. What to do")),
        p("H1", &t("A The questions")),
        p(
            "Normal",
            &[
                link("walls", "Section 1.1"),
                t(", "),
                link("walls", "1.1"),
                t(" and "),
                link("walls", "the walls"),
            ]
            .concat(),
        ),
    ]
    .concat();
    let text = with(&most);
    assert!(text.contains("#set heading(numbering: \"1.1\")"), "{text}");
    for wanted in [
        "= Summary <unnumbered>",
        "\n= What we found\n",
        "\n== _Walls_ <walls>\n",
        "\n= What to do\n",
        "= A The questions <unnumbered>",
        "#ref(<walls>), #ref(<walls>, supplement: none)",
        "#link(<walls>)[the walls]",
    ] {
        assert!(text.contains(wanted), "{wanted} in {text}");
    }
    // Few with one, or one that is wrong, and they are words.
    for few in [
        ["1 One", "2 Two", "Three", "Four", "Five"],
        ["1 One", "2 Two", "4 Three", "4 Four", "5 Five"],
    ] {
        let text = with(&few.map(|h| p("H1", &t(h))).concat());
        assert!(
            text.contains("\n= 1 One\n") && !text.contains("numbering: \"1.1\""),
            "{text}"
        );
    }
}

#[test]
fn what_is_left_out_is_said() {
    let text_box = format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:docPr name="Box"/><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>"#,
        p("Normal", &t("In a box"))
    );
    let (text, notes) = body(
        &[
            p(
                "Normal",
                &[
                    t("Kept"),
                    format!("<w:ins>{}</w:ins>", t(" added")),
                    "<w:del><w:r><w:delText> gone</w:delText></w:r></w:del>".into(),
                    r#"<w:r><w:footnoteReference w:id="1"/></w:r>"#.into(),
                    r#"<w:r><w:endnoteReference w:id="1"/></w:r>"#.into(),
                    r#"<w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#.into(),
                    text_box,
                ]
                .concat(),
            ),
            p("Normal", &picture("emf", "An old drawing")),
            r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#.into(),
            p("Code", &t("let a = 1")),
            p("Code", &t("  a + 1")),
            r#"<w:sectPr><w:headerReference r:id="head"/><w:footerReference r:id="foot"/><w:pgSz w:w="16838" w:h="11906"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#.into(),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "Kept added#footnote[A footnote.]#footnote[A endnote.]✓\n\nIn a box\n\nAn old drawing\n\n#pagebreak()\n\n```\nlet a = 1\n  a + 1\n```"
    );
    let all = notes.join("\n");
    for has in ["tracked changes", "Endnotes", "box", "old.emf"] {
        assert!(all.contains(has), "{has} is not in\n{all}");
    }
    let imported = read(&document("<w:sectPr><w:footerReference r:id=\"foot\"/><w:pgSz w:w=\"16838\" w:h=\"11906\"/></w:sectPr>")).unwrap();
    assert!(
        imported.main.contains("flipped: true") && imported.main.contains("numbering:"),
        "{}",
        imported.main
    );
}

#[test]
fn headers_and_footers_become_the_ones_for_all_pages() {
    let part = |root: &str, inside: &str| format!("<w:{root} {NAMES}>{inside}</w:{root}>");
    let with = |body: &str, edges: &[(&str, &str)], settings: &str| {
        let kind = |id: &str| {
            if id.starts_with('h') {
                "header"
            } else {
                "footer"
            }
        };
        let links: Vec<String> = edges
            .iter()
            .map(|(id, _)| {
                let kind = kind(id);
                format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{id}.xml"/>"#)
            })
            .collect();
        let links = format!(
            r#"<Relationships><Relationship Id="set" Type="x/settings" Target="settings.xml"/>{}</Relationships>"#,
            links.concat()
        );
        let main = part("document", &format!("<w:body>{body}</w:body>"));
        let settings = part("settings", settings);
        let edges: Vec<(String, String)> = edges
            .iter()
            .map(|(id, inside)| (format!("word/{id}.xml"), part("hdr", inside)))
            .collect();
        let mut parts: Vec<(&str, &[u8])> = vec![
            (
                "_rels/.rels",
                br#"<Relationships><Relationship Id="d" Type="x/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
            ("word/document.xml", main.as_bytes()),
            ("word/_rels/document.xml.rels", links.as_bytes()),
            ("word/settings.xml", settings.as_bytes()),
        ];
        parts.extend(edges.iter().map(|(n, t)| (n.as_str(), t.as_bytes())));
        let imported = read(&package(&parts)).unwrap();
        check(&imported);
        let page = imported.main.lines().find(|l| l.starts_with("#set page("));
        (page.unwrap().to_string(), imported.notes)
    };
    let page = r#"<w:fldSimple w:instr="PAGE"/>"#;
    let all = r#"<w:fldSimple w:instr="NUMPAGES"/>"#;
    let tab = "<w:r><w:tab/></w:r>";
    let words = p("", &t("Words."));

    // Words with signs in them, and a number with the count beside others.
    let edges = [
        ("h1", p("", &t("Harbour #1 *draft*"))),
        (
            "f1",
            p(
                "",
                &[&t("Trust"), tab, tab, &t("Page "), page, &t(" of "), all].concat(),
            ),
        ),
    ];
    let edges: Vec<(&str, &str)> = edges.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="h1"/><w:footerReference w:type="default" r:id="f1"/></w:sectPr>"#;
    let (set, notes) = with(&format!("{words}{section}"), &edges, "");
    assert_eq!(
        set,
        "#set page(paper: \"a4\", numbering: \"1 of 1\", number-align: right, header: [Harbour \\#1 \\*draft\\*], footer: [Trust #h(1fr) #context counter(page).display(both: true)])"
    );
    assert!(notes.is_empty(), "{notes:?}");

    // A first page and a first part of their own. Those for facing pages
    // are not used.
    let edges = [
        ("h1", p("", &t("Contents"))),
        ("h2", p("", &t("The report"))),
        (
            "h3",
            p("", &[&t("Minister"), "<w:r><w:drawing/></w:r>"].concat()),
        ),
        ("h4", p("", &t("Left"))),
        ("f1", p("", page)),
    ];
    let edges: Vec<(&str, &str)> = edges.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let body = format!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="h1"/><w:footerReference w:type="default" r:id="f1"/></w:sectPr></w:pPr></w:p>{words}<w:sectPr><w:headerReference w:type="default" r:id="h2"/><w:headerReference w:type="first" r:id="h3"/><w:headerReference w:type="even" r:id="h4"/><w:pgNumType w:fmt="lowerRoman"/><w:titlePg/></w:sectPr>"#
    );
    let (set, notes) = with(&body, &edges, "");
    assert_eq!(
        set,
        "#set page(paper: \"a4\", numbering: \"i\", number-align: left, header: [The report])"
    );
    assert_eq!(
        notes,
        [
            "The header and footer in Quoin are words, the same on every page. Left out: “Contents”, “Minister” and a picture.",
            "The header and footer are now on the first page too."
        ]
    );
    let (_, notes) = with(&body, &edges, "<w:evenAndOddHeaders/>");
    assert!(notes[0].contains("“Left”"), "{notes:?}");
}

/// Comment `id`, whose one paragraph has the number `id` too.
fn comment(id: u8, who: &str, words: &str) -> String {
    format!(
        r#"<w:comment w:id="{id}" w:author="{who}" w:date="2026-12-24T10:0{id}:00Z" w:initials="A"><w:p w14:paraId="{id}"><w:r><w:annotationRef/></w:r>{}</w:p></w:comment>"#,
        t(words)
    )
}

fn from(id: u8) -> String {
    format!(r#"<w:commentRangeStart w:id="{id}"/>"#)
}

fn to(id: u8) -> String {
    format!(
        r#"<w:commentRangeEnd w:id="{id}"/><w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="{id}"/></w:r>"#
    )
}

/// The words each comment is on, and what is said, one line for each.
fn remarks(imported: &Imported) -> Vec<String> {
    let line = |r: &quoin_import::Remark| {
        let words = r.at.clone().map_or("nowhere", |at| &imported.main[at]);
        let said: Vec<String> = r
            .messages
            .iter()
            .map(|m| format!("{}: {}", m.author, m.text))
            .collect();
        let settled = if r.resolved { " (settled)" } else { "" };
        format!("{words} / {}{settled}", said.join(" / "))
    };
    imported.comments.iter().map(line).collect()
}

#[test]
fn comments_come_in_on_their_words() {
    let cell = p("Normal", &[from(5), t("Ten"), to(5)].concat());
    let text = [
        p("H1", &[from(1), t("The quay"), to(1)].concat()),
        // Over marks, inside a word and with answers.
        p(
            "Normal",
            &[
                t("It is "),
                from(2),
                from(3),
                r("<w:b/>", "old"),
                t(" and "),
                to(3),
                r("<w:i/>", "sm"),
                from(4),
                r("<w:i/>", "all"),
                to(4),
                to(2),
                t(", so mind the edge."),
            ]
            .concat(),
        ),
        format!("<w:tbl>{}</w:tbl>", row(&["Boats", &cell])),
        // Over two paragraphs, and one that holds a place and no words.
        p("Normal", &[t("Come "), from(6), t("in May.")].concat()),
        p(
            "Normal",
            &[t("Or June"), to(6), t(" at most"), to(7), t(".")].concat(),
        ),
        // Starting a line that has to be kept from being a list.
        p(
            "Normal",
            &[from(8), t("- not"), to(8), t(" a list")].concat(),
        ),
        p("Caption", &[from(9), t("Figure 1: A boat"), to(9)].concat()),
        p("Normal", &t("The last words.")),
    ]
    .concat();
    let who: String = (1..=9)
        .map(|n| comment(n, "Ada", &format!("No. {n}")))
        .collect();
    // An answer has its own marks, round the same words.
    let answers = r#"<w15:commentEx w15:paraId="2" w15:done="1"/><w15:commentEx w15:paraId="3" w15:paraIdParent="2" w15:done="1"/>"#;
    let plain = read(&document(&text)).unwrap();
    let imported = read(&commented(&text, &who, answers)).unwrap();
    check(&imported);
    assert_eq!(imported.main, plain.main);
    assert_eq!(imported.notes, plain.notes);
    assert_eq!(
        remarks(&imported),
        [
            "The quay / Ada: No. 1",
            "old* and _small / Ada: No. 2 / Ada: No. 3 (settled)",
            "all / Ada: No. 4",
            "Ten / Ada: No. 5",
            "in May.\n\nOr June / Ada: No. 6",
            "most / Ada: No. 7",
            "\\- not / Ada: No. 8",
            "Figure 1: A boat / Ada: No. 9",
        ]
    );
    assert_eq!(imported.comments[0].messages[0].at, "2026-12-24T10:01:00Z");
}

#[test]
fn comments_with_no_place_are_said() {
    let one = [comment(1, "Ada", "Lost"), comment(2, "Ben", "Here")].concat();
    let text = p("Normal", &[t("A "), from(2), t("quay"), to(2)].concat());
    let imported = read(&commented(&text, &one, "")).unwrap();
    assert_eq!(
        remarks(&imported),
        ["nowhere / Ada: Lost", "quay / Ben: Here"]
    );
    assert_eq!(
        imported.notes,
        [
            "The words one comment was on are not in the document. It is with the others in Comments."
        ]
    );
}

#[test]
fn files_that_are_not_word_documents() {
    assert!(
        read(b"plain text")
            .unwrap_err()
            .contains("save it as a .docx")
    );
    assert!(
        read(&[0xd0, 0xcf, 0x11, 0xe0, 0])
            .unwrap_err()
            .contains("password")
    );
    assert!(read(&package(&[("a.txt", b"")])).is_err());
    assert!(read(&package(&[("word/document.xml", b"<w:document")])).is_err());
    // A file cut short, anywhere.
    let whole = document(&p("Normal", &t("Hello")));
    for end in (0..whole.len()).step_by(97) {
        let _ = read(&whole[..end]);
    }
}

#[test]
fn endless_nesting_ends() {
    let wrap = |open: &str, close: &str, n: usize| {
        format!(
            "{}{}{}",
            open.repeat(n),
            p("Normal", &t("deep")),
            close.repeat(n)
        )
    };
    for n in [20, 400] {
        for (open, close) in [
            ("<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl>"),
            ("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>"),
        ] {
            if let Ok(imported) = read(&document(&wrap(open, close, n))) {
                check(&imported);
            }
        }
        let f = "<m:rad><m:e>".repeat(n) + "<m:r><m:t>x</m:t></m:r>" + &"</m:e></m:rad>".repeat(n);
        if let Ok(imported) = read(&document(&p("Normal", &format!("<m:oMath>{f}</m:oMath>")))) {
            check(&imported);
        }
    }
}

/// A paragraph that ends a section, whose next one goes on under it.
fn ends(words: &str, before: &str, columns: u8) -> String {
    let words = if words.is_empty() {
        String::new()
    } else {
        t(words)
    };
    format!(
        "<w:p><w:pPr>{before}{}</w:pPr>{words}</w:p>",
        section(columns)
    )
}

fn section(columns: u8) -> String {
    format!(r#"<w:sectPr><w:type w:val="continuous"/><w:cols w:num="{columns}"/></w:sectPr>"#)
}

#[test]
fn a_section_that_runs_on_does_not_cut_a_list_in_two() {
    let under = r#"<w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr>"#;
    for columns in [1, 2] {
        let made = read(&document(
            &[
                item(1, 0, "One"),
                ends("Under one", under, columns),
                item(1, 1, "Under it too"),
                item(1, 0, "Two"),
                section(columns),
            ]
            .concat(),
        ))
        .unwrap();
        let main = made.main;
        let whole = "- One\n  - Under one\n  - Under it too\n- Two\n";
        assert!(main.replace('+', "-").ends_with(whole), "{main}");
    }
}

#[test]
fn a_section_in_columns_is_part_of_the_page() {
    // #501. Word gives the last section the columns when the end is in them.
    let long = "All the words that go before what is in the columns.";
    let made = |parts: &[String]| {
        let made = read(&document(&parts.concat())).unwrap();
        assert!(!made.main.contains("page(columns"), "{}", made.main);
        (
            made.main.split_once(long).unwrap().1.to_string(),
            made.notes,
        )
    };
    let two = "\n\n#columns(2, gutter: 2em)[\n\nButter\n\nEggs\n\n]\n";
    let last = [
        ends(long, "", 1),
        p("Normal", &t("Butter")),
        p("Normal", &t("Eggs")),
        section(2),
    ];
    assert_eq!(made(&last), (two.to_string(), vec![]));
    let middle = [
        ends(long, "", 1),
        p("Normal", &t("Butter")),
        ends("Eggs", "", 2),
        p("Normal", &t("Mix.")),
        section(1),
    ];
    assert_eq!(made(&middle), (format!("{two}\nMix.\n"), vec![]));
    // Four are more than there is here for part of a page.
    let four = [
        ends(long, "", 1),
        ends("Eggs", "", 4),
        p("Normal", &t("Mix.")),
        section(1),
    ];
    let (text, notes) = made(&four);
    assert_eq!(text, "\n\nEggs\n\nMix.\n");
    assert_eq!(notes.len(), 1);
}

/// Issue #552.
#[test]
fn a_paper_has_its_names_and_abstract_across_its_columns() {
    let long = "The books give a date, a time and a hand. ".repeat(9);
    let paper = |front: &[String]| {
        let rest = [p("Normal", &t(&long)), section(2)].concat();
        read(&document(&(front.concat() + &rest))).unwrap().main
    };
    let main = paper(&[
        p("Normal", &t("Dark nights")),
        p("Normal", &t("P. Nair")),
        ends("We counted the nights.", "", 1),
    ]);
    let want = "Dark nights\n\nP. Nair\n\nWe counted the nights.\n\n#columns(2, gutter: 2em)[\n\nThe books";
    assert!(main.contains(want), "{main}");
    assert!(!main.contains("columns: 2"), "{main}");
    // A title alone does without.
    let main = paper(&[ends("Dark nights", "", 1)]);
    assert!(main.contains("columns: 2"), "{main}");
}

#[test]
fn a_table_longer_than_a_page_stays_in_its_column() {
    let with = |rows: usize| {
        let row = format!("<w:tr><w:tc>{}</w:tc></w:tr>", p("Normal", &t("Hull")));
        let table = format!("<w:tbl>{}</w:tbl>", row.repeat(rows));
        read(&document(
            &[
                ends("Before.", "", 2),
                table,
                ends("", "", 1),
                p("Normal", &t("After.")),
                section(2),
            ]
            .concat(),
        ))
        .unwrap()
    };
    let one = |made: &Imported| made.notes.iter().any(|n| n.contains("fit on one page"));
    let short = with(30);
    assert!(short.main.contains("scope: \"parent\""), "{}", short.main);
    assert!(!one(&short));
    let long = with(31);
    assert!(!long.main.contains("#figure"), "{}", long.main);
    assert!(long.main.contains("#table(") && one(&long));
}

#[test]
fn sections_on_their_side_are_turned() {
    let section = |w: u32, h: u32, more: &str| {
        format!(
            r#"<w:sectPr>{more}<w:pgSz w:w="{w}" w:h="{h}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
        )
    };
    let ends =
        |words: &str, section: &str| format!("<w:p><w:pPr>{section}</w:pPr>{}</w:p>", t(words));
    let (up, side) = (section(11906, 16838, ""), section(16838, 11906, ""));
    let same = section(11906, 16838, r#"<w:type w:val="continuous"/>"#);
    let read = |parts: &[String]| read(&document(&parts.concat())).unwrap();
    let made = read(&[
        ends("One.", &up),
        ends("Wide.", &side),
        ends("Three.", &up),
        ends("Four.", &same),
        p("Normal", &t("Five.")),
        up.clone(),
    ]);
    assert!(made.main.contains("paper: \"a4\""), "{}", made.main);
    assert!(
        made.main.ends_with("One.\n\n#set page(flipped: true)\n\nWide.\n\n#set page(flipped: false)\n\nThree.\n\nFour.\n\n#pagebreak()\n\nFive.\n"),
        "{}",
        made.main
    );
    assert!(!made.notes.iter().any(|n| n.contains("Sections")));

    // How the document starts is how it is set.
    let made = read(&[ends("Wide.", &side), p("Normal", &t("Up.")), up.clone()]);
    assert!(made.main.contains("flipped: true"), "{}", made.main);
    assert!(
        made.main
            .ends_with("Wide.\n\n#set page(flipped: false)\n\nUp.\n"),
        "{}",
        made.main
    );

    // A paper without a name is turned from what it is.
    let (up, side) = (section(8000, 9000, ""), section(9000, 8000, ""));
    let made = read(&[ends("Wide.", &side), p("Normal", &t("Up.")), up]);
    assert!(
        made.main
            .ends_with("Wide.\n\n#set page(flipped: true)\n\nUp.\n"),
        "{}",
        made.main
    );
}

#[test]
fn a_paragraph_stands_where_word_has_it_whichever_way_it_runs() {
    let set =
        |settings: &str, words: &str| format!("<w:p><w:pPr>{settings}</w:pPr>{}</w:p>", t(words));
    let (bidi, far) = ("<w:bidi/>", r#"<w:jc w:val="right"/>"#);
    let hebrew = "המעבורת מאחרת בלילה";
    let paragraphs = [
        set(bidi, hebrew),
        // The end of a line is on the left.
        set(&format!("{bidi}{far}"), hebrew),
        // Put on the right by hand, by someone who had not found the button.
        set(far, hebrew),
        set("", hebrew),
        set("", "In English"),
        set(bidi, "English among it"),
    ];
    let made = read(&document(&paragraphs.concat())).unwrap().main;
    assert!(
        made.contains("#set text(lang: \"he\", size: 11pt)"),
        "{made}"
    );
    let left = |words: &str| format!("#align(left)[{words}]");
    let expected = [
        hebrew,
        &left(hebrew),
        hebrew,
        hebrew,
        &left("In English"),
        "English among it\n",
    ];
    assert!(made.ends_with(&expected.join("\n\n")), "{made}");

    // One such paragraph in an English document.
    let (made, _) = body(&format!(
        "{}{}",
        p("Normal", &t("He wrote this one evening:")),
        set(bidi, hebrew)
    ));
    assert_eq!(
        made,
        format!("He wrote this one evening:\n\n#align(right)[{hebrew}]")
    );
}

/// A file whose list goes 1. then 1.1, (a) and (i), as agreements do.
fn agreement(body: &str) -> Imported {
    let level = |at: u8, count: &str, text: &str| {
        format!(
            r#"<w:lvl w:ilvl="{at}"><w:start w:val="1"/><w:numFmt w:val="{count}"/><w:lvlText w:val="{text}"/></w:lvl>"#
        )
    };
    let levels = [
        level(0, "decimal", "%1."),
        level(1, "decimal", "%1.%2"),
        level(2, "lowerLetter", "(%3)"),
        level(3, "lowerRoman", "(%4)"),
    ]
    .concat();
    let schedules = [
        level(0, "decimal", "Schedule %1"),
        level(1, "upperRoman", "Part %2"),
        level(2, "decimal", "%3."),
    ]
    .concat();
    let part = |root: &str, inside: &str| format!("<w:{root} {NAMES}>{inside}</w:{root}>");
    let main = part("document", &format!("<w:body>{body}</w:body>"));
    let list = format!(
        r#"<w:abstractNum w:abstractNumId="1">{levels}</w:abstractNum><w:abstractNum w:abstractNumId="2">{schedules}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num>"#
    );
    let imported = read(&package(&[
        ("word/document.xml", main.as_bytes()),
        (
            "word/_rels/document.xml.rels",
            br#"<Relationships><Relationship Id="s" Type="x/styles" Target="styles.xml"/><Relationship Id="n" Type="x/numbering" Target="numbering.xml"/></Relationships>"#,
        ),
        ("word/styles.xml", part("styles", STYLES).as_bytes()),
        ("word/numbering.xml", part("numbering", &list).as_bytes()),
    ]))
    .unwrap();
    check(&imported);
    imported
}

/// A paragraph in the list of an agreement.
fn clause(style: &str, level: u8, runs: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr>{runs}</w:p>"#
    )
}

fn marked(name: &str, words: &str) -> String {
    format!(
        r#"<w:bookmarkStart w:id="1" w:name="{name}"/>{}<w:bookmarkEnd w:id="1"/>"#,
        t(words)
    )
}

/// What the clauses of an agreement are in Typst, whichever way Word had them.
fn clauses() -> String {
    format!(
        "#set enum(full: true, numbering: {})\n\n= Definitions\n\n+ In this agreement:\n  + the Port is the harbour, and <the-port-is-the-harbour-and>\n  + the Buyer is the council.\n\n= Payment\n\n+ The Buyer pays the Port, see #ref(<the-port-is-the-harbour-and>), and #link(<the-port-is-the-harbour-and>)[(a)] too.\n+ Late payments cost more than those that come in time, as anybody would expect of them.",
        quoin_source::CLAUSES
    )
}

fn points_at_the_port() -> String {
    [
        t("The Buyer pays the Port, see "),
        field(r"REF _Ref1 \r \h", &t("1.1(a)")),
        t(", and "),
        field(r"REF _Ref1 \n \h", &t("(a)")),
        t(" too."),
    ]
    .concat()
}

const LATE: &str =
    "Late payments cost more than those that come in time, as anybody would expect of them.";

#[test]
fn clauses_count_under_their_headings() {
    // The clauses in the text's own style, and then in that of a heading, as
    // many agreements have them.
    for (one, two) in [("Normal", "Normal"), ("H2", "Normal")] {
        let imported = agreement(
            &[
                clause("H1", 0, &t("Definitions")),
                clause(one, 1, &t("In this agreement:")),
                clause(two, 2, &marked("_Ref1", "the Port is the harbour, and")),
                clause(two, 2, &t("the Buyer is the council.")),
                clause("H1", 0, &t("Payment")),
                clause(one, 1, &points_at_the_port()),
                clause(one, 1, &t(LATE)),
            ]
            .concat(),
        );
        assert!(
            imported.main.trim_end().ends_with(&clauses()),
            "{}",
            imported.main
        );
        assert!(
            imported.main.contains("#set heading(numbering: "),
            "{}",
            imported.main
        );
        assert!(imported.main.contains(quoin_source::ITEMS));
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
    }
}

#[test]
fn schedules_keep_their_own_numbers() {
    let schedule = |style: &str, level: u8, runs: &str| {
        clause(style, level, runs).replace(r#"numId w:val="1""#, r#"numId w:val="3""#)
    };
    let see = [
        t("The boats are those in "),
        field(r"REF _Ref1 \r \h", &t("Schedule 1")),
        t("."),
    ];
    let boats = marked("_Ref1", "Boats");
    let bold = boats.replace("<w:r>", "<w:r><w:rPr><w:b/></w:rPr>");
    // With the style of a heading, and only looking like one.
    for (style, first) in [("H1", &boats), ("Normal", &bold)] {
        let imported = agreement(
            &[
                clause("H1", 0, &t("Hire")),
                clause("Normal", 1, &see.concat()),
                schedule(style, 0, first),
                schedule("H2", 1, &t("Rowing")),
                schedule("Normal", 2, &t("Curlew, of 14 feet.")),
                schedule("H2", 1, &t("Sailing")),
                schedule("Normal", 2, &t("Heron, of 20 feet.")),
                schedule("H1", 0, ""),
            ]
            .concat(),
        );
        let expected = "+ The boats are those in #link(<boats>)[Schedule 1].\n\n= Schedule 1: Boats <boats>\n\n== Part I: Rowing <unnumbered>\n\n#set enum(full: false, numbering: \"1.\")\n\n+ Curlew, of 14 feet.\n\n== Part II: Sailing <unnumbered>\n\n+ Heron, of 20 feet.\n\n= Schedule 2 <unnumbered>";
        assert!(
            imported.main.trim_end().ends_with(expected),
            "{style} {}",
            imported.main
        );
    }
}

#[test]
fn lines_to_write_on_are_not_dots() {
    let line = "#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
    for (words, expected) in [
        ("Signed ..............", format!("Signed {line}")),
        ("Signed: ______________ ", format!("Signed: {line}")),
        ("………………", line.to_owned()),
        ("And so on...", "And so on\\...".to_owned()),
    ] {
        assert_eq!(body(&p("Normal", &t(words))).0, expected);
    }
    let (text, _) = body(&p("Normal", &t("The ________ sat on the mat.")));
    assert!(!text.contains("#box"), "{text}");
}

#[test]
fn forms_have_room_to_write_in() {
    let line = "#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
    let control = |kind: &str, words: &str| {
        format!(
            "<w:sdt><w:sdtPr><w:showingPlcHdr/>{kind}</w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>",
            t(words)
        )
    };
    let item = |words: &str| format!(r#"<w:listItem w:displayText="{words}" w:value="{words}"/>"#);
    let hours = format!(
        r#"<w:dropDownList><w:listItem w:displayText="Choose an item." w:value=""/>{}{}</w:dropDownList>"#,
        item("Full time"),
        item("Part time")
    );
    let begin = |data: &str| {
        format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData>{data}</w:ffData></w:fldChar></w:r>"#
        )
    };
    let field = |data: &str, code: &str, shown: &str| {
        let sign = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
        [
            begin(data),
            format!("<w:r><w:instrText> {code} </w:instrText></w:r>"),
            sign("separate"),
            shown.to_owned(),
            sign("end"),
        ]
        .concat()
    };
    let entries = r#"<w:listEntry w:val="Red"/><w:listEntry w:val="Blue"/>"#;
    let signs = r#"<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/>"#;
    for (inside, expected) in [
        (
            t("Name: ") + &control("<w:text/>", "Click or tap here to enter text."),
            format!("Name: {line}"),
        ),
        // Words that somebody chose say what goes there.
        (
            control("<w:text/>", "Name of the school"),
            "Name of the school".into(),
        ),
        (
            t("Hours: ") + &control(&hours, "Choose an item."),
            "Hours: ☐~Full time ☐~Part time".into(),
        ),
        (
            t("Name: ") + &field("<w:textInput/>", "FORMTEXT", &t("\u{2002}\u{2002}")),
            format!("Name: {line}"),
        ),
        (
            t("Name: ") + &field("<w:textInput/>", "FORMTEXT", &t("Ada")),
            "Name: Ada".into(),
        ),
        (
            field(
                &format!("<w:ddList>{entries}</w:ddList>"),
                "FORMDROPDOWN",
                "",
            ),
            "☐~Red ☐~Blue".into(),
        ),
        (
            field(
                &format!(r#"<w:ddList><w:result w:val="1"/>{entries}</w:ddList>"#),
                "FORMDROPDOWN",
                "",
            ),
            "Blue".into(),
        ),
        (
            t("Yes ") + &r(signs, "\u{f0a8}") + &t(" No ") + &r(signs, "o"),
            "Yes ☐ No ☐".into(),
        ),
        (
            t("By ____________ on ____________"),
            format!("By {line} on {line}"),
        ),
    ] {
        let (text, notes) = body(&p("Normal", &inside));
        assert_eq!(text, expected);
        assert!(notes.is_empty(), "{notes:?}");
    }

    // A cell has room for an answer that no words hold open.
    let empty = "<w:p/>".repeat(4);
    let lines = r#"<w:tblPr><w:tblBorders><w:top w:val="single"/></w:tblBorders></w:tblPr>"#;
    let (text, _) = body(&format!("<w:tbl>{lines}{}</w:tbl>", row(&[&empty])));
    assert_eq!(text, "#box(width: 1fr, height: 2cm, stroke: 0.5pt)");
    let high = r#"<w:tr><w:trPr><w:trHeight w:val="1701"/></w:trPr>"#;
    let (text, _) = body(&format!(
        "<w:tbl>{}{}{}</w:tbl>",
        row(&["Name", ""]),
        row(&["Address", &empty]),
        row(&["Notes", ""]).replace("<w:tr>", high),
    ));
    let rows = "[Name], [],\n  [Address], [#v(2cm)],\n  [Notes], [#v(3cm)],";
    assert!(text.contains(rows), "{text}");
}

#[test]
fn minutes_typed_with_tabs_keep_their_places() {
    let line = |settings: &str, runs: &[String]| {
        format!("<w:p><w:pPr>{settings}</w:pPr>{}</w:p>", runs.concat())
    };
    let tab = || "<w:r><w:tab/></w:r>".to_string();
    let hang = r#"<w:ind w:left="1440" w:hanging="1440"/>"#;
    let sums = r#"<w:tabs><w:tab w:val="decimal" w:pos="7000"/></w:tabs><w:ind w:left="720"/>"#;
    let under = r(r#"<w:u w:val="single"/>"#, &" ".repeat(20));
    let made = read(&document(
        &[
            line(hang, &[t("Present:"), tab(), t("Sam Vale,")]),
            line(hang, &[tab(), t("Jo Marsh")]),
            line(hang, &[t("1."), tab(), t("Minutes")]),
            line(hang, &[tab(), t("These were agreed.")]),
            line(sums, &[t("Balance"), tab(), t("£1,240.50")]),
            line(sums, &[t("Hire of hall"), tab(), t("£45.00")]),
            line("", &[t("Signed "), under.clone(), t(" Date "), under]),
        ]
        .concat(),
    ))
    .unwrap();
    let text = made.main.trim_end();
    let rule = "#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
    assert_eq!(
        text.split_once("#hanging-indent").unwrap().1,
        format!(
            "[Present:\\u{{9}}Sam Vale, \\ Jo Marsh]\n\n#hanging-indent[1\\.\\u{{9}}Minutes]\n\nThese were agreed.\n\nBalance #h(1fr) £1,240.50\n\nHire of hall #h(1fr) £45.00\n\nSigned {rule} Date {rule}"
        )
    );
}

#[test]
fn items_in_bold_over_clauses_are_headings() {
    let bold = |words: &str| clause("Normal", 0, &r("<w:b/>", words));
    let clauses_under = |heading: &str| {
        [
            heading.to_owned(),
            clause("Normal", 1, &t("One thing.")),
            clause("Normal", 1, &t("Another.")),
        ]
        .concat()
    };
    let imported =
        agreement(&[clauses_under(&bold("Term")), clauses_under(&bold("Notice"))].concat());
    let (_, body) = imported.main.split_once("= Term\n\n").unwrap();
    assert!(
        body.ends_with("+ One thing.\n+ Another.\n\n= Notice\n\n+ One thing.\n+ Another.\n"),
        "{body}"
    );
    // A list whose first level does not stand out is a list.
    let plain = |words: &str| clause("Normal", 0, &t(words));
    let imported = agreement(
        &[
            clauses_under(&plain("Fruit")),
            clauses_under(&plain("Trees")),
        ]
        .concat(),
    );
    assert!(!imported.main.contains("\n= "), "{}", imported.main);
}

/// A paragraph whose tabs stop at `stops`, with a tab for each `|`.
fn tabbed(stops: &[(&str, u32)], words: &str) -> String {
    let stops: String = stops
        .iter()
        .map(|(side, at)| format!(r#"<w:tab w:val="{side}" w:pos="{at}"/>"#))
        .collect();
    let runs: Vec<String> = words.split('|').map(t).collect();
    let runs = runs.join("<w:r><w:tab/></w:r>");
    format!("<w:p><w:pPr><w:tabs>{stops}</w:tabs></w:pPr>{runs}</w:p>")
}

#[test]
fn a_tab_that_stops_at_the_right_has_words_there() {
    // #424.
    let right = [("left", 720), ("right", 9026)];
    let both = [("center", 4513), ("right", 9026)];
    let imported = read(&document(
        &[
            // Its first words are past the first stop.
            tabbed(&right, "Harbour master|2019 to 2024"),
            tabbed(&both, "Left|Middle|Right"),
            tabbed(&both, "One||two"),
            // Nothing is there to go to the right.
            tabbed(&right, "Harbour master|"),
            // A column in the middle of the page is no side of it.
            tabbed(&[("right", 3000)], "Tea|2.50"),
            tabbed(&[("center", 4513)], "Tea|2.50"),
            tabbed(&[], "Tea|2.50"),
        ]
        .concat(),
    ))
    .unwrap();
    let expected = [
        "Harbour master #h(1fr) 2019 to 2024",
        "Left #h(1fr) Middle #h(1fr) Right",
        "One #h(1fr) two",
        "Harbour master",
        "Tea\\u{9}2.50",
        "Tea\\u{9}2.50",
        "Tea\\u{9}2.50",
    ];
    // After the rule for the tabs, and the settings under it.
    let words = imported.main.rsplit_once("it }\n\n").unwrap().1;
    assert_eq!(words.trim_end(), expected.join("\n\n"));
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
}

#[test]
fn empty_paragraphs_in_a_row_are_empty_space() {
    // #427.
    let empty = p("", "");
    let high = "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"1134\" w:lineRule=\"exact\"/></w:pPr></w:p>";
    let of = |words: &str| p("", &t(words));
    let (words, notes) = body(
        &[
            of("Awarded to"),
            empty.repeat(4),
            of("Sam Lowe"),
            // Two are only there to stand between.
            empty.repeat(2),
            of("for the ferry"),
            high.into(),
            of("May 2026"),
            // These get to the end of the page.
            empty.repeat(6),
            p("", "<w:r><w:br w:type=\"page\"/></w:r>"),
            of("Words."),
            empty.repeat(9),
        ]
        .concat(),
    );
    let expected = [
        "Awarded to",
        "#v(6em)",
        "Sam Lowe",
        "for the ferry",
        "#v(2cm)",
        "May 2026",
        "#pagebreak()",
        "Words.",
    ];
    assert_eq!(words, expected.join("\n\n"));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_line_round_the_page_is_there_when_every_page_has_it() {
    // #428.
    let borders = |kind: &str, more: &str| {
        let side = |s: &str| {
            format!("<w:{s} w:val=\"{kind}\" w:sz=\"12\" w:space=\"24\" w:color=\"auto\"/>")
        };
        let sides = ["top", "left", "bottom", "right"].map(side).concat();
        format!("<w:pgBorders w:offsetFrom=\"page\"{more}>{sides}</w:pgBorders>")
    };
    let of = |first: &str, last: &str| {
        let text = format!(
            "<w:p><w:pPr><w:sectPr>{first}</w:sectPr></w:pPr>{}</w:p>{}<w:sectPr>{last}</w:sectPr>",
            t("One."),
            p("", &t("Two."))
        );
        let made = read(&document(&text)).unwrap();
        (made.main.contains("background: rect("), made.notes.len())
    };
    let double = borders("double", "");
    assert_eq!(of(&double, &double), (true, 0));
    assert_eq!(of("", ""), (false, 0));
    // Only some of the pages have it.
    assert_eq!(of(&double, ""), (false, 1));
    assert_eq!(of("", &double), (false, 1));
    let first = borders("single", " w:display=\"firstPage\"");
    assert_eq!(of(&first, &first), (false, 1));
    assert_eq!(of(&borders("none", ""), ""), (false, 0));
}

#[test]
fn paragraphs_hang_where_the_file_says_so() {
    let hung =
        |ind: &str, words: &str| format!("<w:p><w:pPr><w:ind {ind}/></w:pPr>{}</w:p>", t(words));
    let all = [
        hung(r#"w:left="720" w:hanging="720""#, "Smith (1998)."),
        hung(r#"w:left="720" w:hanging="720""#, "Vale (2004)."),
        hung(r#"w:left="284" w:hanging="284""#, "A narrower one."),
        hung(r#"w:left="720""#, "Set in, and no more."),
        hung(r#"w:left="720" w:hanging="10""#, "Too little to see."),
    ];
    let (text, notes) = body(&all.concat());
    assert_eq!(
        text,
        "#hanging-indent[Smith (1998).]\n\n#hanging-indent[Vale (2004).]\n\n#hanging-indent-2[A narrower one.]\n\nSet in, and no more.\n\nToo little to see."
    );
    assert!(notes.is_empty(), "{notes:?}");
    // One in a cell stays as wide as it is.
    let (text, _) = body(&format!(
        "<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>",
        all[0]
    ));
    assert!(!text.contains("hanging"), "{text}");
}

#[test]
fn tabs_between_words_line_them_up() {
    let tab = "<w:r><w:tab/></w:r>";
    let bold = "<w:r><w:rPr><w:b/></w:rPr><w:t>10:00</w:t></w:r>";
    let line = |parts: &[&str]| p("Normal", &parts.concat());
    let list = "<w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>";
    let text = read(&document(
        &[
            line(&[bold, tab, &t("Gates open")]),
            line(&[&t("Name: "), tab, tab, &t(" Ada"), tab]),
            // The first line set in, and an address on the right.
            line(&[tab, &t("One line in.")]),
            line(&[tab, tab, tab, &t("1 Quay")]),
            line(&[tab]),
            format!("<w:p>{list}{}{tab}{}</w:p>", t("Tea"), t("Milk")),
        ]
        .concat(),
    ))
    .unwrap()
    .main;
    let words = text.replace("\\u{9}", "→");
    assert!(
        words.contains("\n*10:00*→Gates open\n\nName:→→Ada\n\nOne line in.\n\n→→→1 Quay\n\n"),
        "{words}"
    );
    assert!(words.contains("Tea Milk"), "{words}");
    assert!(text.contains("#show \"\\t\": h(1.27cm)"), "{text}");
}

/// How the numbers of the pages look, and where they start again.
#[test]
fn sections_that_count_their_pages_from_the_start_again() {
    let read = |sections: [&str; 3], foot: &str| {
        let part = |name: &str, inside: &str| {
            format!(r#"<w:{name} xmlns:w="w" xmlns:r="r">{inside}</w:{name}>"#)
        };
        let end = |more: &str| format!("<w:p><w:pPr><w:sectPr>{more}</w:sectPr></w:pPr></w:p>");
        let foot = part("ftr", &p("", foot));
        let refers = r#"<w:footerReference w:type="default" r:id="f"/>"#;
        let body = [
            p("", &t("One.")),
            end(&format!("{refers}{}", sections[0])),
            p("", &t("Two.")),
            end(sections[1]),
            p("", &t("Three.")),
            format!("<w:sectPr>{}</w:sectPr>", sections[2]),
        ];
        let main = part("document", &format!("<w:body>{}</w:body>", body.concat()));
        let parts: [(&str, &[u8]); 4] = [
            (
                "_rels/.rels",
                br#"<Relationships><Relationship Id="d" Type="x/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
            ("word/document.xml", main.as_bytes()),
            (
                "word/_rels/document.xml.rels",
                br#"<Relationships><Relationship Id="f" Type="x/footer" Target="f.xml"/></Relationships>"#,
            ),
            ("word/f.xml", foot.as_bytes()),
        ];
        let imported = self::read(&package(&parts)).unwrap();
        check(&imported);
        imported.main
    };
    let number = r#"<w:fldSimple w:instr=" PAGE "/>"#;
    let front = r#"<w:pgNumType w:fmt="lowerRoman"/>"#;
    let start = r#"<w:pgNumType w:start="1"/>"#;
    let main = read([front, start, r#"<w:type w:val="oddPage"/>"#], number);
    assert!(main.contains("numbering: \"i\""), "{main}");
    let words = "One.\n\n#pagebreak()\n#set page(numbering: \"1\")\n#counter(page).update(1)\n#pagebreak(weak: true)\n\nTwo.\n\n#pagebreak(to: \"odd\")\n\nThree.\n";
    assert!(main.ends_with(words), "{main}");
    // The cover is page 0, so the page after it is page 1 (issue #554).
    let main = read([r#"<w:pgNumType w:start="0"/>"#, "", ""], number);
    let words = "One.\n\n#pagebreak()\n#counter(page).update(1)\n#pagebreak(weak: true)\n\nTwo.\n\n#pagebreak()\n\nThree.\n";
    assert!(main.ends_with(words), "{main}");
    // No page has a number.
    let main = read([front, start, ""], "");
    let words = "One.\n\n#pagebreak()\n\nTwo.\n\n#pagebreak()\n\nThree.\n";
    assert!(main.ends_with(words), "{main}");
}

#[test]
fn a_cell_with_a_colour_behind_it_is_a_box() {
    let boxed = |table: &str, cell: &str| {
        let inside = [p("H1", &t("Summary")), p("Normal", &t("All is well."))].concat();
        format!(
            "<w:tbl><w:tblPr>{table}</w:tblPr><w:tr><w:tc><w:tcPr>{cell}</w:tcPr>{inside}</w:tc></w:tr></w:tbl>"
        )
    };
    let shade = |fill: &str| format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#);
    let line = |side: &str| format!(r#"<w:{side} w:val="single" w:sz="8" w:color="1A7F37"/>"#);
    let read = |xml: &str| {
        let imported = read(&document(xml)).unwrap();
        check(&imported);
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
        let (from, to) = ("#boxed[\n\n= Summary", "\n\nAll is well.\n\n]");
        let main = &imported.main;
        assert!(main.contains(from) && main.contains(to), "{main}");
        common::styles(&imported)
    };
    let set_in = r#"<w:tblInd w:w="567" w:type="dxa"/>"#;
    let styles = read(&boxed(set_in, &shade("FFF2CC")));
    assert!(styles.contains("#fff2cc"), "{styles}");
    assert!(styles.contains("left: 1cm"), "{styles}");
    // Only a line down the side, and lines all round, which are left out.
    let left = format!("<w:tcBorders>{}</w:tcBorders>", line("left"));
    let styles = read(&boxed("", &left));
    assert!(styles.contains("#1a7f37"), "{styles}");
    assert!(!styles.contains("fill"), "{styles}");
    let round = ["left", "top", "right", "bottom"].map(line).concat();
    let round = format!("<w:tblBorders>{round}</w:tblBorders>");
    let styles = read(&boxed(&round, &shade("E2EFDA")));
    assert!(styles.contains("#e2efda"), "{styles}");
    assert!(!styles.contains("#1a7f37"), "{styles}");
}

/// A page or column break can come before, among or after a paragraph's words,
/// and Word goes on to a new page where there is one column (issue #458).
#[test]
fn breaks_stand_where_they_were_among_the_words() {
    let br = |on: &str| format!("<w:r><w:br w:type=\"{on}\"/></w:r>");
    let text = |columns: &str| {
        body(
            &[
                p("", &[t("One."), br("page")].concat()),
                p("", &[br("column"), t("Two.")].concat()),
                p("", &[t("Three "), br("column"), t("and four.")].concat()),
                p("H1", &[br("page"), t("Five")].concat()),
                format!("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>{columns}</w:sectPr>"),
            ]
            .concat(),
        )
        .0
    };
    let on = |column: &str| {
        [
            "One.",
            "#pagebreak()",
            column,
            "Two.",
            "Three",
            column,
            "and four.",
            "#pagebreak()",
            "= Five",
        ]
        .join("\n\n")
    };
    assert_eq!(text("<w:cols w:num=\"2\"/>"), on("#colbreak()"));
    let one = on("#pagebreak()").replacen("#pagebreak()\n\n", "", 1);
    assert_eq!(text(""), one);
}

#[test]
fn words_that_stand_out_by_their_size_keep_it() {
    let sized = |halves: u32, words: &str| r(&format!("<w:sz w:val=\"{halves}\"/>"), words);
    // A file whose runs all say the size they have, which the style does not.
    let usual = sized(
        24,
        "Words of the usual size go on for most of the text, as they do.",
    );
    let first = "<w:framePr w:dropCap=\"drop\" w:lines=\"3\"/>";
    let cell = |words: &str| format!("<w:tc>{}</w:tc>", p("", &sized(18, words)));
    let text = [
        p("", &usual),
        p(
            "",
            &[
                sized(24, "Then "),
                sized(48, "large"),
                sized(26, " and nearly."),
            ]
            .concat(),
        ),
        format!("<w:p><w:pPr>{first}</w:pPr>{}</w:p>", sized(110, "O")),
        p("", &sized(24, "nce upon a time.")),
        format!(
            "<w:tbl><w:tr>{}{}</w:tr></w:tbl>",
            cell("Small"),
            cell("table")
        ),
        p("H1", &sized(40, "All large")),
    ];
    let (main, _) = body(&text.concat());
    assert!(
        main.contains("Then #text(size: 2em)[large] and nearly."),
        "{main}"
    );
    // The letter that Word sets on its own starts its word again.
    assert!(main.contains("\n\nOnce upon a time."), "{main}");
    assert_eq!(main.matches("size: ").count(), 1, "{main}");
}

#[test]
fn text_boxes_keep_their_colour_and_border() {
    let shape = |looks: &str, words: &str| {
        format!(
            r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:docPr name="Box"/><wps:wsp><wps:spPr>{looks}</wps:spPr><wps:txbx><w:txbxContent>{}{}</w:txbxContent></wps:txbx></wps:wsp></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>"#,
            p("Normal", &t(words)),
            p("Normal", &t("More"))
        )
    };
    let yellow = r#"<a:solidFill><a:srgbClr val="FFF2CC"/></a:solidFill>"#;
    let (text, _) = body(
        &[
            p("Normal", &[t("One"), shape(yellow, "Filled")].concat()),
            p(
                "Normal",
                &[t("Two"), shape("<a:ln><a:solidFill/></a:ln>", "Lined")].concat(),
            ),
            p(
                "Normal",
                &[
                    t("Three"),
                    shape("<a:noFill/><a:ln><a:noFill/></a:ln>", "Neither"),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    assert!(
        text.contains("One\n\n#boxed[\n\nFilled\n\nMore\n\n]"),
        "{text}"
    );
    assert!(
        text.contains("Two\n\n#boxed-2[\n\nLined\n\nMore\n\n]"),
        "{text}"
    );
    assert!(text.contains("Three\n\nNeither\n\nMore"), "{text}");
}

#[test]
fn text_boxes_from_before_2010_keep_theirs() {
    let old = |looks: &str| {
        format!(
            r#"<w:r><w:pict><v:shape {looks}><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></w:r>"#,
            p("Normal", &t("Inside"))
        )
    };
    let said = |looks: &str| body(&p("Normal", &[t("Beside"), old(looks)].concat())).0;
    let red = said(r##"fillcolor="#ff0000 [3204]" stroked="f""##);
    assert!(red.contains("#boxed[Inside]"), "{red}");
    let plain = said(r#"filled="f" stroked="f""#);
    assert!(plain.contains("Beside\n\nInside"), "{plain}");
}

#[test]
fn a_cover_from_words_gallery_starts_with_its_title() {
    let bound = |name: &str, words: &str, empty: bool| {
        let empty = if empty { "<w:showingPlcHdr/>" } else { "" };
        format!(
            r#"<w:sdt><w:sdtPr>{empty}<w:dataBinding w:xpath="/ns0:coreProperties[1]/ns1:{name}[1]"/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>"#,
            t(words)
        )
    };
    let shape = |inside: String| {
        format!(
            r#"<wps:wsp><wps:spPr><a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent>{inside}</w:txbxContent></wps:txbx></wps:wsp>"#
        )
    };
    let title = [
        p("Normal", &bound("title", "Harbour safety", false)),
        p("Normal", &bound("subject", "A review", false)),
    ];
    let by = [
        p("Normal", &bound("creator", "Jo Marsh", false)),
        p("Normal", &bound("Company", "[Company name]", true)),
    ];
    let group = [shape(by.concat()), shape(title.concat())].concat();
    let cover = format!(
        r#"<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Cover Pages"/></w:docPartObj></w:sdtPr><w:sdtContent>{}{}</w:sdtContent></w:sdt>"#,
        p(
            "Normal",
            &format!("<w:r><w:drawing><wps:group>{group}</wps:group></w:drawing></w:r>")
        ),
        p("Normal", r#"<w:r><w:br w:type="page"/></w:r>"#)
    );
    let text = read(&document(&(cover + &p("Normal", &t("Words.")))))
        .unwrap()
        .main;
    assert!(
        text.ends_with(
            "#title[Harbour safety]\n\n_A review_\n\nJo Marsh\n\n#pagebreak()\n\nWords.\n"
        ),
        "{text}"
    );
}

#[test]
fn headings_in_cells_do_not_say_that_they_have_no_number() {
    let words = p("H1", &t("Profile")) + &p("Normal", &t("Boats."));
    let cell = format!("<w:tc>{words}</w:tc>");
    let table = format!("<w:tbl><w:tr>{cell}{cell}</w:tr></w:tbl>");
    let text = read(&document(&(table + &p("Normal", &t("Words.")))))
        .unwrap()
        .main;
    assert!(text.contains("= Profile"), "{text}");
    assert!(!text.contains("unnumbered"), "{text}");
}

#[test]
fn a_file_is_called_what_its_first_large_line_says() {
    let large = |half: u32| {
        format!(r#"<w:r><w:rPr><w:sz w:val="{half}"/></w:rPr><w:t>Fuelling a boat</w:t></w:r>"#)
    };
    let name = |first: &str| {
        let body = [
            p("Normal", first),
            p("H1", &t("Purpose")),
            p("Normal", &t("To fuel boats without spills.")),
        ];
        let text = read(&document(&body.concat())).unwrap().main;
        let (_, rest) = text.split_once("document(title: \"").unwrap();
        rest.split_once('"').unwrap().0.to_string()
    };
    assert_eq!(name(&large(40)), "Fuelling a boat");
    assert_eq!(name(&large(22)), "Purpose");
}

/// (#545)
/// Issue #546.
#[test]
fn words_set_out_in_columns_with_tabs_are_a_table() {
    let row = |stops: &[u32], look: &str, words: &[&str]| {
        let stops = stops
            .iter()
            .map(|at| format!(r#"<w:tab w:val="left" w:pos="{at}"/>"#));
        let words = words
            .iter()
            .map(|w| format!("<w:r><w:rPr>{look}</w:rPr><w:t>{w}</w:t></w:r>"));
        format!(
            "<w:p><w:pPr><w:tabs>{}</w:tabs></w:pPr>{}</w:p>",
            stops.collect::<String>(),
            words.collect::<Vec<_>>().join("<w:r><w:tab/></w:r>")
        )
    };
    let day = [1700, 5600];
    let words = |body: &[String]| {
        let main = read(&document(&body.concat())).unwrap().main;
        main.trim_end().to_string()
    };
    let programme = [
        row(&day, "<w:b/>", &["Time", "Session", "Room"]),
        row(&day, "", &["9:30", "Welcome from the chair", "Main hall"]),
        row(&day, "", &["11:00", "Break"]),
        p("Normal", &t("Bring your badge.")),
    ];
    let main = words(&programme);
    let table = "  stroke: none,\n  table.header[Time][Session][Room],\n  \
                 [9:30], [Welcome from the chair], [Main hall],\n  \
                 [11:00], [Break], [],\n)\n\nBring your badge.";
    assert!(
        main.contains("#table(\n  columns: (1fr, 2.29fr, "),
        "{main}"
    );
    assert!(main.ends_with(table), "{main}");

    // Two columns do as they are, and so does a number that somebody typed,
    // or words that go past where the next ones are meant to start.
    let long = "The hall by the old harbour wall";
    for as_they_are in [
        row(&[2500], "", &["Ada Holt", "Harbour master"]),
        row(&[500, 3000], "", &["(a)", "The hall", "is open"]),
        row(&day, "", &[long, "is open", "to all"]),
    ] {
        let main = words(&[as_they_are]);
        assert!(!main.contains("#table(\n"), "{main}");
    }
}

#[test]
fn the_lines_of_an_address_stay_together() {
    let line = |more: &str, words: &str| {
        format!(
            r#"<w:p><w:pPr><w:spacing w:after="0"/>{more}</w:pPr>{}</w:p>"#,
            t(words)
        )
    };
    let bold = |words: &str| {
        let words = format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{words}</w:t></w:r>");
        format!(r#"<w:p><w:pPr><w:spacing w:after="0"/></w:pPr>{words}</w:p>"#)
    };
    let right = r#"<w:jc w:val="right"/>"#;
    let words = |body: &[String]| {
        let main = read(&document(&body.concat())).unwrap().main;
        main.trim_end().to_string()
    };
    let letter = [
        line(right, "Harbour Trust"),
        line(right, "Quay Street"),
        line("", "Ms A. Okoro"),
        line("", "Town Hall"),
        p("Normal", &t("Lowport")),
        p("Normal", &t("Dear Ms Okoro")),
        p("Normal", &t("Yours sincerely")),
        "<w:p/>".repeat(3),
        bold("Rosa Vale"),
        line("", "Chair"),
    ];
    let made = words(&letter);
    assert!(
        made.ends_with(
            "#align(right)[Harbour Trust \\ Quay Street]\n\nMs A. Okoro \\ Town Hall \\ Lowport\n\nDear Ms Okoro\n\nYours sincerely\n\n#v(4.5em)\n\n*Rosa Vale* \\ Chair"
        ),
        "{made}"
    );
    // The same in the middle, as on an invitation.
    let middle = r#"<w:jc w:val="center"/>"#;
    let made = words(&[
        line(middle, "on Saturday 5 June"),
        line(middle, "at 7 for 7.30 pm"),
    ]);
    let want = "#align(center)[on Saturday 5 June \\ at 7 for 7.30 pm]";
    assert!(made.ends_with(want), "{made}");
    // Tidy up the document makes headings, lists and the like of these.
    for (first, second) in [
        (line(right, "Quay"), line(middle, "Harbour")),
        (bold("Apologies"), line("", "Jo Marsh")),
        (line("", "1. Apologies"), line("", "2. Minutes")),
        (line("", "• Nets"), line("", "• Ropes")),
        (line("", "It rained."), line("", "Nobody came")),
        (line("", "Nets"), line("", "Table 1: Nets")),
        (line("", "Nets"), line(r#"<w:ind w:left="720"/>"#, "Ropes")),
        (p("Normal", &t("Nets")), line("", "Ropes")),
    ] {
        let made = words(&[first, second]);
        assert!(!made.contains(" \\ "), "{made}");
    }
}

/// Room to draw in is not made for a second time by all of the table.
#[test]
fn rows_to_draw_in_are_as_high_as_they_were() {
    let high = |cells: &[&str]| {
        row(cells).replacen(
            "<w:tr>",
            r#"<w:tr><w:trPr><w:trHeight w:val="1400"/></w:trPr>"#,
            1,
        )
    };
    let table = format!(
        "<w:tbl>{}{}{}</w:tbl>",
        row(&["State", "Drawing"]),
        high(&["Solid", ""]),
        high(&["Gas", ""])
    );
    let main = read(&document(&table)).unwrap().main;
    assert_eq!(main.matches("[#v(2.5cm)]").count(), 2, "{main}");
    assert!(!main.contains("inset"), "{main}");
}

/// As most colleges ask for (#544).
#[test]
fn an_essay_keeps_its_first_lines_and_long_quotations() {
    let ind =
        |ind: &str, words: &str| format!("<w:p><w:pPr><w:ind {ind}/></w:pPr>{}</w:p>", t(words));
    let first = |words: &str| ind(r#"w:firstLine="720""#, words);
    let long = "The harbour was built in 1840, and the trade that came with it changed the town more than any law did.";
    let bell =
        "When the boats came in the bell was rung, and all who could carry went down to the quay.";
    let essay = |set: &str, bell: &str| {
        let flush = |words: &str| p("Normal", &t(words));
        let body = [
            ["Rosa Vale", "HIST 204", "9 May 2026"].map(flush).concat(),
            p("H1", &t("Herring and Law")),
            first(long) + &first(long),
            ind(set, bell),
            first(long),
            flush("The Law"),
            first(long),
        ];
        read(&document(&body.concat())).unwrap().main
    };
    let both = essay(r#"w:left="720" w:right="720""#, bell);
    // The one under the heading too (#551).
    let all = "first-line-indent: (amount: 3.3em, all: true)";
    assert!(both.contains(all), "{both}");
    assert!(
        both.contains("\n\n#no-indent[Rosa Vale \\ HIST 204 \\ 9 May 2026]\n\n"),
        "{both}"
    );
    let quoted = |text: &str| text.contains("\n#quote(block: true)[When the boats");
    assert!(quoted(&both), "{both}");
    // From the left alone, it takes where it is from to say so.
    let left = r#"w:left="1440""#;
    assert!(!quoted(&essay(left, bell)));
    assert!(quoted(&essay(left, &format!("{bell} (Okoro 14)"))));
    // Where most of the text is so far in, it is the page that is narrow.
    let narrow = ind(r#"w:left="720" w:right="720""#, long).repeat(4);
    let narrow = read(&document(&narrow)).unwrap().main;
    assert!(!narrow.contains("quote("), "{narrow}");
}

#[test]
fn lines_further_apart_in_most_of_the_text_stay_so() {
    let spaced = |line: u32, words: &str| {
        let ind = r#"<w:ind w:firstLine="720"/>"#;
        format!(
            r#"<w:p><w:pPr><w:spacing w:line="{line}" w:lineRule="auto"/>{ind}</w:pPr>{}</w:p>"#,
            t(words)
        )
    };
    let text = |line: u32| {
        let body = [
            p("Normal", &t("Jo Marsh")),
            spaced(line, "The harbour was quiet when Rosa came down."),
            spaced(line, "Nobody answered, though the boat knocked."),
        ];
        read(&document(&body.concat())).unwrap().main
    };
    let double = text(480);
    assert!(
        double.contains("em, leading: 1.7em, spacing: 1.7em)"),
        "{double}"
    );
    assert!(text(360).contains("leading: 1.1em, spacing: 1.1em"));
    assert!(!text(259).contains("leading"));
}

/// Issue #547.
#[test]
fn labels_gaps_empty_rows_and_clauses_that_stand_further_in_stay() {
    let words = |body: &str| {
        let main = read(&document(body)).unwrap().main;
        main.trim_end().to_string()
    };
    let label = |of: &str, what: &str| {
        format!(
            r#"<w:p><w:pPr><w:tabs><w:tab w:val="left" w:pos="2000"/></w:tabs></w:pPr>{}<w:r><w:tab/></w:r>{}</w:p>"#,
            t(of),
            t(what)
        )
    };
    // These would not be under each other with tabs.
    let bank = words(&[label("Bank:", "Quay"), label("Sort code:", "00-00-00")].concat());
    let table = "  stroke: none,\n  [Bank:], [Quay],\n  [Sort code:], [00-00-00],\n)";
    assert!(bank.ends_with(table), "{bank}");
    let level = words(&[label("2019", "Oars"), label("2020", "Nets")].concat());
    assert!(
        level.ends_with("2019\\u{9}Oars\n\n2020\\u{9}Nets"),
        "{level}"
    );

    let gaps = words(&p("Normal", &t("   Yes   No.   Or     both   ")));
    assert!(gaps.ends_with("Yes\\u{9}No. Or\\u{9}both"), "{gaps}");

    let row = |words: [&str; 2]| {
        let cells = words.map(|w| format!("<w:tc>{}</w:tc>", p("Normal", &t(w))));
        format!("<w:tr>{}</w:tr>", cells.concat())
    };
    let rows = [["Oars", "4"], ["", ""], ["Nets", ""]].map(row).concat();
    let filled = words(&format!("<w:tbl>{rows}</w:tbl>"));
    assert!(
        filled.contains("  [Oars], [4],\n  [#v(0.5cm)], [],\n  [Nets], [],\n"),
        "{filled}"
    );

    let clause = |left: u32, words: &str| {
        format!(
            r#"<w:p><w:pPr><w:ind w:left="{left}" w:hanging="720"/></w:pPr>{}</w:p>"#,
            t(words)
        )
    };
    let imported = read(&document(
        &[clause(720, "2.1 Go"), clause(1440, "(a) by day")].concat(),
    ));
    let imported = imported.unwrap();
    let lines = "#hanging-indent[2.1 Go]\n\n#hanging-indent-2[(a) by day]";
    assert!(imported.main.contains(lines), "{}", imported.main);
}

/// Issue #549.
#[test]
fn a_picture_that_words_go_round_is_one_of_its_own() {
    let float = |side: &str| {
        format!(
            r#"<w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="margin">{side}</wp:positionH><wp:extent cx="1800000" cy="1200000"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="1" name="P" descr="Scones"/><a:graphic><a:blip r:embed="pic"/></a:graphic></wp:anchor></w:drawing></w:r>"#
        )
    };
    let right = float("<wp:align>right</wp:align>");
    let start = float("<wp:posOffset>0</wp:posOffset>");
    let text = [
        p("H1", &(right.clone() + &t("Cheese scones"))),
        p(
            "",
            &(t("Eat them warm. ") + &start + &t("They keep for a day.")),
        ),
        p("", &right),
        p("", &t("Easy   |   Makes 8")),
    ];
    let main = read(&document(&text.concat())).unwrap().main;
    let image = r#"image("assets/quay.png", alt: "Scones", width: 5cm)"#;
    let expected = format!(
        "#align(right, {image})\n\n= Cheese scones\n\n#{image}\n\nEat them warm. They keep for a day.\n\n#align(right, {image})\n\nEasy | Makes 8\n"
    );
    assert!(main.ends_with(&expected), "{main}");
}

/// Issue #549.
#[test]
fn what_says_more_of_a_dish_is_under_it() {
    let dish = |name: &str, price: &str| {
        let words = t(name) + "<w:r><w:tab/></w:r>" + &t(price);
        format!(
            r#"<w:p><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9026"/></w:tabs><w:spacing w:after="0"/></w:pPr>{words}</w:p>"#
        )
    };
    let more = |words: &str, look: &str| {
        format!(
            r#"<w:p><w:pPr><w:spacing w:after="120"/></w:pPr><w:r><w:rPr>{look}</w:rPr><w:t>{words}</w:t></w:r></w:p>"#
        )
    };
    let text = [
        dish("Fish pie", "£12"),
        more("With haddock, prawns and peas.", "<w:i/>"),
        dish("Risotto", "£10"),
        dish("Sandwich", "£8"),
        more("Puddings", "<w:b/>"),
    ];
    let dots = "#box(width: 1fr, repeat(gap: 0.2em)[.])";
    assert_eq!(
        body(&text.concat()).0,
        format!(
            "Fish pie {dots} £12 \\ _With haddock, prawns and peas._\n\nRisotto {dots} £10\n\nSandwich {dots} £8\n\n*Puddings*"
        )
    );
}

/// Issue #549.
#[test]
fn a_line_under_words_in_a_cell_stays() {
    let ruled = |words: &str| {
        format!(
            r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="8" w:color="1F3864"/></w:pBdr></w:pPr>{}</w:p>"#,
            t(words)
        )
    };
    let row = format!(
        "<w:tr><w:tc>{}</w:tc><w:tc>{}{}</w:tc></w:tr>",
        p("", &t("Contact")),
        ruled("Education"),
        p("", &t("Hull"))
    );
    let sized = format!(
        r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6000"/></w:tblGrid>{row}</w:tbl>"#
    );
    let inside = body(&sized).0;
    let expected = "[\n    Education\n\n    #line(length: 100%)\n\n    Hull\n  ]";
    assert!(inside.contains(expected), "{inside}");
    // A column that fits its words has no width to give a line.
    let inside = body(&format!("<w:tbl><w:tblPr/><w:tblGrid/>{row}</w:tbl>")).0;
    assert!(!inside.contains("#line"), "{inside}");
}

/// Issue #549.
#[test]
fn an_address_with_a_line_under_it_is_a_link() {
    let lined = |words: &str| {
        format!(
            r#"<w:r><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr><w:t>{words}</w:t></w:r>"#
        )
    };
    let of = |words: &str| body(&p("", &(t("See ") + &lined(words) + &t(" now.")))).0;
    let link = |to: &str, words: &str| format!("See #link(\"{to}\")[{words}] now.");
    assert_eq!(
        of("jobs@example.org"),
        link("mailto:jobs@example.org", "jobs\\@example.org")
    );
    assert_eq!(
        of("www.example.org/jobs"),
        link("https://www.example.org/jobs", "www.example.org/jobs")
    );
    for words in ["e.g.", "a@b", "this one"] {
        assert!(!of(words).contains("#link"), "{words}");
    }
}

/// Issue #549.
#[test]
fn words_in_a_dark_box_are_white() {
    let settings = r#"<w:pPr><w:shd w:val="clear" w:fill="1F3864"/></w:pPr>"#;
    let text = format!(
        "<w:p>{settings}{}</w:p>{}",
        t("Duties"),
        p("", &t("Words."))
    );
    let made = read(&document(&text)).unwrap();
    assert!(made.main.contains("#boxed[Duties]"), "{}", made.main);
    let styles = &made
        .files
        .iter()
        .find(|f| f.0 == "quoin-styles.typ")
        .unwrap()
        .1;
    let styles = String::from_utf8(styles.clone()).unwrap();
    let look =
        "text(fill: rgb(\"#ffffff\"), { show heading: set text(fill: rgb(\"#ffffff\")); body })";
    assert!(styles.contains(look), "{styles}");
}

/// Issue #549.
#[test]
fn sums_over_a_merged_total_are_on_the_right_by_column() {
    let right = |words: &str| {
        format!(
            r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr>{}</w:p>"#,
            t(words)
        )
    };
    let row = |cells: &[String]| format!("<w:tr>{}</w:tr>", cells.concat());
    let cell = |inside: String| format!("<w:tc>{inside}</w:tc>");
    let total = format!(
        r#"<w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr>{}</w:tc>"#,
        right("Total")
    );
    let rows = [
        row(&[cell(p("", &t("Tea"))), cell(right("2")), cell(right("£3"))]),
        row(&[cell(p("", &t("Milk"))), cell(right("1")), cell(right("£1"))]),
        row(&[total, cell(right("£4"))]),
    ];
    let inside = body(&format!("<w:tbl><w:tblPr/>{}</w:tbl>", rows.concat())).0;
    assert_eq!(
        inside,
        "#table(\n  columns: 3,\n  align: (auto, right, right),\n  stroke: none,\n  [Tea], [2], [£3],\n  [Milk], [1], [£1],\n  table.cell(colspan: 2, align: right)[Total], [£4],\n)"
    );
}

/// Issue #549.
#[test]
fn labels_with_room_beside_them_are_no_heading_row() {
    let bold = |words: &str| format!("<w:tc>{}</w:tc>", p("", &r("<w:b/>", words)));
    let row = |a: &str, b: &str| {
        format!(
            "<w:tr>{}<w:tc><w:p/></w:tc>{}<w:tc><w:p/></w:tc></w:tr>",
            bold(a),
            bold(b)
        )
    };
    let rows = row("Name:", "Week:") + &row("Team:", "Manager:");
    let inside = body(&format!("<w:tbl><w:tblPr/>{rows}</w:tbl>")).0;
    assert!(!inside.contains("table.header"), "{inside}");
    // A name that starts with a letter is signed over.
    let letter = p("", &t("Yours sincerely,")) + &"<w:p/>".repeat(3) + &p("", &t("N. Okoro"));
    assert_eq!(body(&letter).0, "Yours sincerely,\n\n#v(4.5em)\n\nN. Okoro");
}

/// Issue #549.
#[test]
fn lines_to_sign_on_share_the_room_there_is() {
    let line = "#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
    let tab = "<w:r><w:tab/></w:r>";
    let signed = p(
        "",
        &[&t("Signed: ______________"), tab, &t("Date: __________")].concat(),
    );
    let text = body(&signed).0;
    // A tab holds the words before it in a box, which leaves the line no room.
    assert_eq!(text, format!("Signed: {line} Date: {line}"));
    // One before the line stays.
    let name = p("", &[&t("Name"), tab, &t("______________")].concat());
    assert_eq!(body(&name).0, format!("Name\\u{{9}}{line}"));
}

/// Issue #549.
#[test]
fn lines_in_the_middle_with_one_colour_behind_them_are_in_one_box() {
    let line = |words: &str| {
        let look = r#"<w:shd w:val="clear" w:color="auto" w:fill="C00000"/><w:jc w:val="center"/>"#;
        format!("<w:p><w:pPr>{look}</w:pPr>{}</w:p>", t(words))
    };
    let text = body(&(line("Summer fair") + &line("12 June") + &p("", &t("Stalls")))).0;
    assert!(
        text.ends_with(
            "#boxed[\n\n#align(center)[Summer fair]\n\n#align(center)[12 June]\n\n]\n\nStalls"
        ),
        "{text}"
    );
    // Dots before others are lines to write on too.
    let slip = p("", &t("Name: ……………… Class: ............"));
    let line = "#box(width: 1fr, height: 1.8em, stroke: (bottom: 0.5pt))";
    assert_eq!(body(&slip).0, format!("Name: {line} Class: {line}"));
}

/// Issue #553.
#[test]
fn a_picture_in_the_middle_of_a_cell_stays_there() {
    let middle =
        |inner: &str| format!(r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>{inner}</w:p>"#);
    let picture = picture("pic", "The quay");
    let cell = |words: &str| format!("<w:tc>{}{}</w:tc>", middle(&picture), middle(&t(words)));
    let row = format!("<w:tr>{}{}</w:tr>", cell("Mug"), cell("Clock"));
    let text = body(&format!("<w:tbl><w:tblPr/>{row}</w:tbl>")).0;
    assert!(text.contains("  align: (center, center),\n"), "{text}");
    assert!(!text.contains("#align("), "{text}");
}

/// Issue #553.
#[test]
fn two_empty_lines_after_the_end_of_a_letter_are_room_to_sign() {
    let letter =
        |close: &str| body(&(p("", &t(close)) + &"<w:p/>".repeat(2) + &p("", &t("J. Marsh")))).0;
    let signed = "Yours sincerely,\n\n#v(3em)\n\nJ. Marsh";
    assert_eq!(letter("Yours sincerely,"), signed);
    assert_eq!(letter("The end"), "The end\n\nJ. Marsh");
}

/// Issue #553.
#[test]
fn words_under_the_picture_of_a_step_are_in_it_too() {
    let set_in = r#"<w:pPr><w:ind w:left="720"/></w:pPr>"#;
    let shown = format!("<w:p>{set_in}{}</w:p>", picture("pic", "The quay"));
    let under = format!("<w:p>{set_in}{}</w:p>", t("Seen from the pier"));
    let steps = item(1, 0, "Open") + &shown + &under + &item(1, 0, "Pay");
    let text = body(&steps).0;
    assert!(
        text.ends_with("width: 5cm)\n\n  Seen from the pier\n+ Pay"),
        "{text}"
    );
}

/// Issue #554.
#[test]
fn a_chart_is_one_of_quoins_own_and_smart_art_a_list() {
    let drawn = |inside: &str| {
        let about = r#"<wp:docPr id="1" name="Chart 2"/>"#;
        format!(
            "<w:r><w:drawing><wp:inline>{about}<a:graphic>{inside}</a:graphic></wp:inline></w:drawing></w:r>"
        )
    };
    let (chart, smart) = (
        drawn(r#"<c:chart xmlns:c="x" r:id="chart"/>"#),
        drawn(r#"<d:relIds xmlns:d="x" r:dm="smart"/>"#),
    );
    let caption = p(
        "Caption",
        &(t("Figure ") + &field("SEQ Figure", &t("1")) + &t(": By branch")),
    );
    let all = p("", &(t("Before.") + &chart + &t("After."))) + &p("", &chart) + &caption;
    let all = all + &p("", &smart);
    let imported = read(&document(&all)).unwrap();
    let call = |file: &str| {
        format!(
            "  data-chart(\"/data/{file}.csv\", kind: \"column\", x: \"Branch\", y: (\"2025\", \"Series 2\"), x-title: \"Branch\"),"
        )
    };
    let title = "#align(center)[*Visits*]";
    let alt = "  alt: \"Column chart: Visits\",\n)";
    let expected = format!(
        "Before.\n\n{title}\n\n#figure(\n{}\n  numbering: none,\n{alt}\n\nAfter.\n\n{title}\n\n#figure(\n{}\n  caption: [By branch],\n{alt}\n\n- Ask\n- Count\n  - Twice\n",
        call("chart1"),
        call("chart1-2")
    );
    assert!(imported.main.ends_with(&expected), "{}", imported.main);
    let file = |name: &str| {
        let found = imported.files.iter().find(|(path, _)| path == name);
        String::from_utf8(found.unwrap().1.clone()).unwrap()
    };
    assert_eq!(
        file("data/chart1.csv"),
        "Branch,2025,Series 2\n\"Hillside, old\",4.4,\nQuay,3,5\n"
    );
    assert!(file("quoin-data.typ").contains("#let data-chart("));
    assert_eq!(imported.notes.len(), 2, "{:?}", imported.notes);
}

/// Issue #554.
#[test]
fn the_heading_over_a_table_of_contents_is_its_title() {
    let list = p("TOC1", &field("TOC \\o", &t("One 1")));
    let over = |style: &str, words: &str| {
        let text = body(&(p(style, &t(words)) + &list + &p("H1", &t("One")))).0;
        text.split("\n\n").take(2).collect::<Vec<_>>().join("|")
    };
    assert_eq!(over("H1", "Contents"), "#outline()|= One");
    assert_eq!(
        over("", "Table of contents"),
        "#outline(title: [Table of contents])|= One"
    );
    assert_eq!(over("H1", "Report"), "= Report|#outline()");
}

/// Issue #554.
#[test]
fn captions_of_tables_stay_above_them() {
    let caption = p(
        "Caption",
        &(t("Table ") + &field("SEQ Table", &t("1")) + &t(": Tides")),
    );
    let table = format!(
        "<w:tbl><w:tblPr/><w:tr>{0}{0}</w:tr></w:tbl>",
        format!("<w:tc>{}</w:tc>", p("", &t("1.2")))
    );
    let rule = quoin_source::CAPTIONS_ABOVE;
    let main = |body: String| read(&document(&body)).unwrap().main;
    assert!(main(caption.clone() + &table).contains(rule));
    assert!(!main(table + &caption).contains(rule));
}

#[test]
fn the_page_that_something_is_on_is_followed() {
    let body = [
        p("H1", r#"<w:bookmarkStart w:id="1" w:name="_Ref1"/><w:r><w:t>Lines</w:t></w:r><w:bookmarkEnd w:id="1"/>"#),
        p("Normal", &(t("See page ") + &field(r"PAGEREF _Ref1 \h", &t("3")) + &t("."))),
        p("Normal", &(t("Lines, ") + &field(r"PAGEREF _Ref1 \h", &t("3")))),
        p("Normal", &(t("It is on page ") + &field(r"PAGEREF _Gone \h", &t("9")))),
    ]
    .concat();
    let made = read(&document(&format!(
        "{body}<w:sectPr><w:footerReference r:id=\"foot\"/></w:sectPr>"
    )))
    .unwrap()
    .main;
    assert!(
        made.ends_with(
            "= Lines <lines>\n\nSee #ref(<lines>, form: \"page\").\n\nLines, 3\n\nIt is on page 9\n"
        ),
        "{made}"
    );
    // Typst has no such reference where the pages have no numbers.
    let made = read(&document(&body)).unwrap().main;
    assert!(made.contains("See page 3."), "{made}");
}

#[test]
fn dots_go_up_to_the_side_of_a_column() {
    let dots = |name: &str, number: &str| {
        let words = [t(name), "<w:r><w:tab/></w:r>".into(), t(number)].concat();
        format!(
            r#"<w:p><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="4150"/></w:tabs><w:spacing w:after="0"/></w:pPr>{words}</w:p>"#
        )
    };
    let list = dots("Bakery", "960 100") + &dots("Church office", "960 003");
    let made = |columns: u8| {
        let ends = format!("<w:p><w:pPr>{}</w:pPr></w:p>", section(columns));
        let top = format!("<w:p><w:pPr>{}</w:pPr></w:p>", section(1));
        let body = p("Normal", &t("List")) + &top + &list + &ends + &p("Normal", &t("End."));
        read(&document(&body)).unwrap().main
    };
    let two = made(2);
    assert!(
        two.contains(&format!(
            "Bakery #{dots} 960 100 \\ Church office #{dots} 960 003",
            dots = quoin_source::DOTS
        )),
        "{two}"
    );
    assert!(!made(1).contains(quoin_source::DOTS));
}

/// Issue #563: two paragraphs that somebody joined with changes tracked are
/// one, and one that went leaves nothing behind.
#[test]
fn paragraphs_joined_with_changes_tracked_are_one() {
    let gone = r#"<w:pPr><w:rPr><w:del w:id="1" w:author="Sam"/></w:rPr></w:pPr>"#;
    let took = r#"<w:del w:id="2" w:author="Sam"><w:r><w:delText>All this went.</w:delText></w:r></w:del>"#;
    let joined = [
        format!("<w:p>{gone}{}</w:p>", t("First half")),
        format!("<w:p>{gone}{took}</w:p>"),
        p("Normal", &t(" and second.")),
        p("Normal", &t("Another.")),
        format!("<w:p>{gone}{}</w:p>", t("The last.")),
    ];
    let main = body(&joined.concat()).0;
    assert!(
        main.ends_with("First half and second.\n\nAnother.\n\nThe last."),
        "{main}"
    );
}

/// Issue #563: LibreOffice says of every file that long words are broken and
/// of every paragraph that they aren't, and not which style is the usual one.
#[test]
fn a_file_that_libreoffice_saved_looks_as_it_did() {
    let part = |name: &str, inside: &str| format!("<w:{name} {NAMES}>{inside}</w:{name}>");
    let styles = part(
        "styles",
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial"/></w:rPr></w:rPrDefault>
<w:pPrDefault><w:pPr><w:suppressAutoHyphens w:val="true"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:styleId="Heading"><w:name w:val="Heading"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing w:before="0" w:after="200"/><w:jc w:val="both"/></w:pPr>
<w:rPr><w:sz w:val="20"/><w:lang w:val="en-GB"/></w:rPr></w:style>"#,
    );
    let file = package(&[
        (
            "word/_rels/document.xml.rels",
            br#"<Relationships><Relationship Id="s" Type="x/styles" Target="styles.xml"/><Relationship Id="t" Type="x/settings" Target="settings.xml"/></Relationships>"#,
        ),
        (
            "word/document.xml",
            part("document", &format!("<w:body>{}{}</w:body>", p("Normal", &t("One line")), p("Normal", &t("Another")))).as_bytes(),
        ),
        ("word/styles.xml", styles.as_bytes()),
        (
            "word/settings.xml",
            part("settings", r#"<w:autoHyphenation w:val="true"/>"#).as_bytes(),
        ),
    ]);
    let main = read(&file).unwrap().main;
    assert!(main.contains("size: 10pt, hyphenate: false)"), "{main}");
    assert!(main.contains("justify: true"), "{main}");
    assert!(main.ends_with("One line\n\nAnother\n"), "{main}");
}

/// Issue #564: a table with one of Word's designs has its colours, its bold
/// first column and its bold last row, where the table has them on.
#[test]
fn a_table_with_one_of_words_designs_keeps_its_colours() {
    let part = |name: &str, inside: &str| format!("<w:{name} {NAMES}>{inside}</w:{name}>");
    let of = |kind: &str, bold: bool, fill: &str| {
        let bold = if bold { "<w:rPr><w:b/></w:rPr>" } else { "" };
        let fill = match fill {
            "" => String::new(),
            f => format!(r#"<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="{f}"/></w:tcPr>"#),
        };
        format!(r#"<w:tblStylePr w:type="{kind}">{bold}{fill}</w:tblStylePr>"#)
    };
    let design = |id: &str, looks: &[String]| {
        let looks = looks.concat();
        format!(
            r#"<w:style w:type="table" w:styleId="{id}"><w:name w:val="{id}"/><w:tblPr><w:tblBorders><w:insideH w:val="single" w:sz="4"/></w:tblBorders></w:tblPr>{looks}</w:style>"#
        )
    };
    let blue = [
        of("firstRow", true, "4472C4"),
        of("lastRow", true, ""),
        of("firstCol", true, ""),
        of("band1Horz", false, "D9E2F3"),
    ];
    let grey = [of("firstRow", true, ""), of("band1Horz", false, "F2F2F2")];
    let styles = format!("{STYLES}{}{}", design("Blue", &blue), design("Grey", &grey));
    let styles = part("styles", &styles);
    let row = |words: [&str; 2]| {
        let cells = words.map(|w| format!("<w:tc>{}</w:tc>", p("Normal", &t(w))));
        format!("<w:tr>{}</w:tr>", cells.concat())
    };
    let rows = [
        ["Berth", "Boats"],
        ["North", "12"],
        ["South", "9"],
        ["All", "21"],
    ]
    .map(row);
    let table = |style: &str, look: &str| {
        let rows = rows.concat();
        let main = format!(
            r#"<w:body><w:tbl><w:tblPr><w:tblStyle w:val="{style}"/><w:tblLook w:val="{look}"/></w:tblPr>{rows}</w:tbl></w:body>"#
        );
        let file = package(&[
            (
                "word/_rels/document.xml.rels",
                br#"<Relationships><Relationship Id="s" Type="x/styles" Target="styles.xml"/></Relationships>"#,
            ),
            ("word/document.xml", part("document", &main).as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
        ]);
        let imported = read(&file).unwrap();
        check(&imported);
        imported.main
    };
    let main = table("Blue", "04A0");
    let text = "#table(
  columns: 2,
  stroke: (x: none, y: 0.5pt),
  fill: (_, y) => if y == 0 { rgb(\"#4472c4\") } else if calc.even(y) { rgb(\"#4472c4\").lighten(80%) },
  table.header[Berth][Boats],
  [*North*], [12],
  [*South*], [9],
  [*All*], [21],
)";
    assert!(main.contains(text), "{main}");
    assert!(main.contains(quoin_source::LIGHT_WORDS), "{main}");
    // The last row and no first column, and no colours in the rows.
    let main = table("Blue", "0660");
    assert!(main.contains("{ rgb(\"#4472c4\") },\n"), "{main}");
    assert!(main.contains("  [North], [12],\n"), "{main}");
    assert!(main.contains("  [*All*], [*21*],\n"), "{main}");
    let main = table("Grey", "0420");
    assert!(main.contains("calc.even(y) { luma(242) },\n"), "{main}");
    assert!(main.contains("table.header[Berth][Boats]"), "{main}");
    assert!(!main.contains(quoin_source::LIGHT_WORDS), "{main}");
}

/// Insert > Cross-reference > Footnote, "formatted" (issue #582).
#[test]
fn a_footnote_marked_twice_is_one_note() {
    let bookmark = |id: u8, name: &str, inside: &str| {
        format!(
            r#"<w:bookmarkStart w:id="{id}" w:name="{name}"/>{inside}<w:bookmarkEnd w:id="{id}"/>"#
        )
    };
    let mark = |kind: &str| {
        format!(
            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{kind}Reference w:id="1"/></w:r>"#
        )
    };
    let high = r(r#"<w:vertAlign w:val="superscript"/>"#, "1");
    let (text, notes) = body(
        &[
            // One may come before the note that it is for.
            p(
                "Normal",
                &[
                    t("Early"),
                    field(r"NOTEREF _Ref2 \f \h", &high),
                    t(" and "),
                    bookmark(5, "_Ref1", &mark("footnote")),
                    t("so."),
                ]
                .concat(),
            ),
            p(
                "Normal",
                &[
                    t("Late"),
                    bookmark(6, "_Ref2", &mark("endnote")),
                    t(" and again"),
                    field(r"NOTEREF _Ref1 \f \h", &high),
                    r#"<w:fldSimple w:instr=" NOTEREF _Ref1 \f \h "><w:r><w:t>1</w:t></w:r></w:fldSimple>"#.into(),
                    t(", see note "),
                    field(r"NOTEREF _Ref1 \h", &t("1")),
                    t("."),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    assert_eq!(
        text,
        "Early#footnote(<note>) and #footnote[A footnote.]<note-2>so.\n\n\
         Late#footnote[A endnote.]<note> and again#footnote(<note-2>)#footnote(<note-2>), see note 1."
    );
    // The number among the words stays as it is, and is told of.
    assert!(
        notes.iter().any(|n| n.contains("other values")),
        "{notes:?}"
    );

    // One whose first mark was struck out has nothing to be a mark of.
    let gone = bookmark(5, "_Ref1", &mark("footnote"));
    let (text, _) = body(&p(
        "Normal",
        &[
            t("So"),
            format!("<w:del>{gone}</w:del>"),
            field(r"NOTEREF _Ref1 \f \h", &high),
            t(" it is."),
        ]
        .concat(),
    ));
    assert_eq!(text, "So it is.");
}
