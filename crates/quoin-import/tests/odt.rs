// SPDX-License-Identifier: AGPL-3.0-or-later
//! LibreOffice's own documents become what the same ones from Word do (issue
//! #565). Most are written here by hand, as small as shows the point;
//! `odt/piers.odt` is a whole one that LibreOffice made.

mod common;

use std::io::{Cursor, Write};

use common::{Folder, check, styles};
use quoin_import::{Imported, import};
use zip::write::SimpleFileOptions;

const NAMES: &str = r#"xmlns:office="o" xmlns:style="s" xmlns:text="t" xmlns:table="b" xmlns:draw="d" xmlns:fo="f" xmlns:svg="v" xmlns:xlink="x" xmlns:dc="c" xmlns:meta="m" xmlns:loext="l" xmlns:number="n""#;

const STYLES: &str = r##"
<style:default-style style:family="paragraph"><style:text-properties fo:font-size="11pt" fo:language="en" fo:country="GB"/></style:default-style>
<style:style style:name="Standard" style:family="paragraph" style:class="text"/>
<style:style style:name="Text_20_body" style:display-name="Text body" style:family="paragraph" style:parent-style-name="Standard" style:class="text"/>
<style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="1" style:class="text"/>
<style:style style:name="Heading_20_2" style:display-name="Heading 2" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="2" style:class="text"/>
<style:style style:name="Caption" style:family="paragraph" style:parent-style-name="Standard" style:class="extra"/>
<style:style style:name="Table" style:family="paragraph" style:parent-style-name="Caption" style:class="extra"/>
<style:style style:name="Figure" style:family="paragraph" style:parent-style-name="Caption" style:class="extra"/>
<style:style style:name="Key_20_message" style:display-name="Key message" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:background-color="#ddeeff"/></style:style>
<style:style style:name="Source_20_Text" style:display-name="Source Text" style:family="text"><style:text-properties style:font-name="Liberation Mono" fo:font-family="'Liberation Mono'"/></style:style>
"##;

/// One dark dot.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde, 0, 0, 0, 0x0c, b'I', b'D', b'A', b'T',
    0x08, 0xd7, 0x63, 0x60, 0x60, 0x60, 0, 0, 0, 4, 0, 1, 0x27, 0x34, 0x27, 0x0a, 0, 0, 0, 0, b'I',
    b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
];

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn read(bytes: &[u8]) -> Result<Imported, String> {
    let folder = Folder::new();
    folder.write("A document.odt", bytes);
    import(&folder.path("A document.odt"))
}

/// A file with `more` styles, those made for its own words, and `body`.
fn document(more: &str, made: &str, body: &str) -> Vec<u8> {
    let content = format!(
        "<office:document-content {NAMES}><office:automatic-styles>{made}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    let styles = format!(
        "<office:document-styles {NAMES}><office:styles>{STYLES}{more}</office:styles></office:document-styles>"
    );
    zipped(&[
        ("content.xml", content.as_bytes()),
        ("styles.xml", styles.as_bytes()),
        ("Pictures/quay.png", PNG),
    ])
}

/// The text of a document with `body`, without the settings at its top.
#[track_caller]
fn body(made: &str, body: &str) -> String {
    let imported = read(&document("", made, body)).unwrap();
    check(&imported);
    let main = imported.main;
    let from = main.find("\n\n").map_or(0, |at| at + 2);
    main[from..].trim().to_owned()
}

fn p(style: &str, inside: &str) -> String {
    format!("<text:p text:style-name=\"{style}\">{inside}</text:p>")
}

#[test]
fn a_whole_document() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/odt/");
    let imported = import(&std::path::Path::new(folder).join("piers.odt")).unwrap();
    check(&imported);
    let sample = format!("{folder}piers.typ");
    if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
        std::fs::write(&sample, &imported.main).unwrap();
        panic!("The sample is written.");
    }
    let expected = std::fs::read_to_string(&sample).unwrap();
    assert_eq!(imported.main, expected.replace("\r\n", "\n"));
    let numbers = imported
        .files
        .iter()
        .find(|(name, _)| name.ends_with(".csv"));
    let numbers = String::from_utf8(numbers.unwrap().1.clone()).unwrap();
    assert_eq!(
        numbers,
        "Name,North,South\nSpring,12,8\nSummer,15,9.5\nAutumn,9,11\n"
    );
    let comment = &imported.comments[0];
    assert_eq!(comment.messages[0].text, "Is that so?");
    assert_eq!(&imported.main[comment.at.clone().unwrap()], "twice a day");
}

#[test]
fn words_and_their_spaces() {
    let made = r#"
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="T2" style:family="text"><style:text-properties fo:font-style="italic" style:text-position="super 58%"/></style:style>"#;
    let words = "One\n  <text:span text:style-name=\"T1\">bold</text:span>\n and a\n span<text:span text:style-name=\"T2\">th</text:span>, <text:span text:style-name=\"Source_20_Text\">code</text:span><text:line-break/>then <text:a xlink:href=\"https://example.org/a\">a link</text:a>.";
    assert_eq!(
        body(made, &p("Standard", words)),
        "One *bold* and a span_#super[th]_, `code` \\ then #link(\"https://example.org/a\")[a link]."
    );
}

#[test]
fn lists_go_on_and_nest() {
    let made = r#"
<text:list-style style:name="L1"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/></text:list-style>
<text:list-style style:name="L2"><text:list-level-style-bullet text:level="1" text:bullet-char="•"/></text:list-style>"#;
    let item = |inside: &str| format!("<text:list-item>{inside}</text:list-item>");
    let list = |style: &str, more: &str, items: &str| {
        format!("<text:list text:style-name=\"{style}\"{more}>{items}</text:list>")
    };
    let under = list("L2", "", &item(&p("Standard", "A torch")));
    let first = item(&p("Standard", "Pack")) + &item(&(p("Standard", "Bring") + &under));
    let again = list(
        "L1",
        " text:continue-numbering=\"true\"",
        &item(&p("Standard", "Leave")),
    );
    let whole = list("L1", "", &first) + &p("Standard", "And then") + &again;
    assert_eq!(
        body(made, &whole),
        "+ Pack\n+ Bring\n  - A torch\n\nAnd then\n\n3. Leave"
    );
}

#[test]
fn headings_count_where_the_outline_says() {
    let outline = r#"<text:outline-style style:name="Outline"><text:outline-level-style text:level="1" style:num-format="1"/><text:outline-level-style text:level="2" style:num-format="1" text:display-levels="2"/></text:outline-style>"#;
    // One that has no number of its own.
    let made = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Heading_20_1" style:list-style-name=""/>"#;
    let h = |style: &str, level: u8, words: &str| {
        format!(
            "<text:h text:style-name=\"{style}\" text:outline-level=\"{level}\">{words}</text:h>"
        )
    };
    let text = h("P1", 1, "Thanks")
        + &h("Heading_20_1", 1, "Piers")
        + &h("Heading_20_2", 2, "The north one");
    let imported = read(&document(outline, made, &text)).unwrap();
    check(&imported);
    let main = imported.main;
    assert!(main.contains("#set heading(numbering: \"1.1\")"), "{main}");
    let ends = "= Thanks <unnumbered>\n\n= Piers\n\n== The north one\n";
    assert!(main.ends_with(ends), "{main}");
    let plain = read(&document("", made, &text)).unwrap().main;
    assert!(!plain.contains("numbering"), "{plain}");
}

#[test]
fn tables_with_cells_joined_both_ways() {
    let made = r##"
<style:style style:name="C1" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style>
<style:style style:name="C2" style:family="table-column"><style:table-column-properties style:column-width="2cm"/></style:style>
<style:style style:name="A1" style:family="table-cell"><style:table-cell-properties fo:background-color="#1f4e79" fo:border="0.5pt solid #000000"/></style:style>
<style:style style:name="A2" style:family="table-cell"><style:table-cell-properties fo:border="0.5pt solid #000000"/></style:style>"##;
    let cell = |style: &str, more: &str, words: &str| {
        let inside = p("Standard", words);
        format!("<table:table-cell table:style-name=\"{style}\"{more}>{inside}</table:table-cell>")
    };
    let row = |cells: &[String]| format!("<table:table-row>{}</table:table-row>", cells.concat());
    let covered = String::from("<table:covered-table-cell/>");
    let rows = [
        format!(
            "<table:table-header-rows>{}</table:table-header-rows>",
            row(&[
                cell("A1", "", "Pier"),
                cell("A1", " table:number-columns-spanned=\"2\"", "Size"),
                covered.clone(),
            ])
        ),
        row(&[
            cell("A2", " table:number-rows-spanned=\"2\"", "North"),
            cell("A2", "", "120 m"),
            cell("A2", "", "Long"),
        ]),
        row(&[covered, cell("A2", "", "8 m"), cell("A2", "", "Wide")]),
    ];
    let caption = "Table <text:sequence text:name=\"Table\" text:ref-name=\"refTable0\">1</text:sequence>: The piers";
    let whole = format!(
        "{}<table:table><table:table-column table:style-name=\"C1\"/><table:table-column table:style-name=\"C2\" table:number-columns-repeated=\"2\"/>{}</table:table>{}",
        p("Table", caption),
        rows.concat(),
        p(
            "Standard",
            "See <text:sequence-ref text:ref-name=\"refTable0\" text:reference-format=\"category-and-value\">Table 1</text:sequence-ref>."
        ),
    );
    let main = body(made, &whole);
    for part in [
        "columns: (2fr, 1fr, 1fr)",
        "fill: (_, y) => if y == 0 { rgb(\"#1f4e79\") }",
        "table.header([Pier], table.cell(colspan: 2)[Size])",
        "table.cell(rowspan: 2)[North], [120 m], [Long],\n    [8 m], [Wide],",
        "caption: [The piers],\n) <fig-the-piers>",
        "See #ref(<fig-the-piers>).",
    ] {
        assert!(main.contains(part), "{part} in {main}");
    }
}

#[test]
fn pictures_and_the_captions_they_stand_with() {
    let image = "<draw:frame text:anchor-type=\"as-char\" svg:width=\"5cm\" svg:height=\"3cm\"><draw:image xlink:href=\"Pictures/quay.png\"/><svg:desc>The quay</svg:desc></draw:frame>";
    let caption = "Figure <text:sequence text:name=\"Figure\">1</text:sequence>: At low tide";
    let figure = "#figure(\n  image(\"assets/quay.png\", alt: \"The quay\", width: 5cm),\n  caption: [At low tide],\n)";
    // Both in one paragraph, and in a frame of their own.
    let whole = p("Figure", &format!("{image}{caption}"));
    assert_eq!(body("", &whole), figure);
    let framed = format!(
        "<draw:frame text:anchor-type=\"paragraph\"><draw:text-box>{whole}</draw:text-box></draw:frame>Words beside it."
    );
    assert_eq!(
        body("", &p("Standard", &framed)),
        format!("Words beside it.\n\n{figure}")
    );
}

#[test]
fn formulas_and_notes() {
    let formula = "<draw:frame text:anchor-type=\"as-char\"><draw:object><math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mfrac><mi>a</mi><mn>2</mn></mfrac></math></draw:object></draw:frame>";
    let note = "<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p text:style-name=\"Standard\">So it says.</text:p></text:note-body></text:note>";
    let whole = p("Standard", &format!("It is {formula} at most.{note}")) + &p("Standard", formula);
    assert_eq!(
        body("", &whole),
        "It is $frac(a, 2)$ at most.#footnote[So it says.]\n\n$ frac(a, 2) $"
    );
}

#[test]
fn comments_with_their_answers() {
    let comment = |name: &str, more: &str, who: &str, words: &str| {
        format!(
            "<office:annotation office:name=\"{name}\"{more}><dc:creator>{who}</dc:creator><dc:date>2026-12-01T10:00:00</dc:date><text:p>{words}</text:p></office:annotation>"
        )
    };
    let words = format!(
        "It comes in {}{}twice a day<office:annotation-end office:name=\"a\"/><office:annotation-end office:name=\"b\"/>.",
        comment("a", " loext:resolved=\"true\"", "Jo", "Is that so?"),
        comment("b", " loext:parent-name=\"a\"", "Sam", "Mostly.")
    );
    let imported = read(&document("", "", &p("Standard", &words))).unwrap();
    check(&imported);
    let [remark] = &imported.comments[..] else {
        panic!("{:?}", imported.comments);
    };
    assert!(remark.resolved);
    let said = remark
        .messages
        .iter()
        .map(|m| (m.author.as_str(), m.text.as_str()));
    let said: Vec<_> = said.collect();
    assert_eq!(said, [("Jo", "Is that so?"), ("Sam", "Mostly.")]);
    assert_eq!(&imported.main[remark.at.clone().unwrap()], "twice a day");
}

#[test]
fn citations_that_zotero_made() {
    let item = "ZOTERO_ITEM CSL_CITATION {&quot;citationItems&quot;:[{&quot;id&quot;:1,&quot;locator&quot;:&quot;12&quot;,&quot;itemData&quot;:{&quot;id&quot;:1,&quot;type&quot;:&quot;book&quot;,&quot;title&quot;:&quot;Lamps&quot;,&quot;author&quot;:[{&quot;family&quot;:&quot;Penny&quot;,&quot;given&quot;:&quot;A.&quot;}],&quot;issued&quot;:{&quot;date-parts&quot;:[[2021]]}}}]} RNDabc123";
    let cited = format!(
        "They burn oil <text:reference-mark-start text:name=\"{item}\"/>(Penny, 2021, p. 12)<text:reference-mark-end text:name=\"{item}\"/>."
    );
    let list = format!(
        "<text:section text:name=\"ZOTERO_BIBL {{}} CSL_BIBLIOGRAPHY RNDdef456\">{}</text:section>",
        p("Standard", "Penny, A. (2021) Lamps.")
    );
    let imported = read(&document("", "", &(p("Standard", &cited) + &list))).unwrap();
    check(&imported);
    let main = &imported.main;
    assert!(
        main.contains("They burn oil #cite(<penny2021>, supplement: [p. 12])."),
        "{main}"
    );
    assert!(main.contains("#bibliography("), "{main}");
    assert!(!main.contains("Penny, A."), "{main}");
}

#[test]
fn styles_of_its_own_and_boxes_to_fill_in() {
    let tick = "<loext:content-control loext:checkbox=\"true\" loext:checked=\"true\">☒</loext:content-control> I agree";
    let whole = p("Key_20_message", "Mind the step") + &p("Standard", tick);
    let imported = read(&document("", "", &whole)).unwrap();
    check(&imported);
    assert!(
        imported.main.contains("#key-message[Mind the step]"),
        "{}",
        imported.main
    );
    assert!(imported.main.contains("- ☑ I agree"), "{}", imported.main);
    assert!(styles(&imported).contains("#let key-message(body)"));
}

#[test]
fn pages_on_their_side_and_in_columns() {
    let content = format!(
        r#"<office:document-content {NAMES}><office:automatic-styles>
<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="Wide"/>
<style:style style:name="S1" style:family="section"><style:section-properties><style:columns fo:column-count="2"/></style:section-properties></style:style>
</office:automatic-styles><office:body><office:text>{}<text:section text:name="Two" text:style-name="S1">{}</text:section>{}{}</office:text></office:body></office:document-content>"#,
        p("Standard", "Upright."),
        p("Standard", "In two columns."),
        p("Standard", "In one again."),
        p("P1", "On its side.")
    );
    let layout = |name: &str, wide: &str, high: &str| {
        format!(
            r#"<style:page-layout style:name="{name}"><style:page-layout-properties style:num-format="i" fo:page-width="{wide}" fo:page-height="{high}" fo:margin-top="1cm" fo:margin-bottom="2cm" fo:margin-left="3cm" fo:margin-right="3cm"><style:background-image xlink:href="Pictures/quay.png" style:repeat="stretch"/></style:page-layout-properties><style:header-style><style:header-footer-properties fo:min-height="1cm" fo:margin-bottom="0.5cm"/></style:header-style></style:page-layout>"#
        )
    };
    let styles = format!(
        r#"<office:document-styles {NAMES}><office:styles>{STYLES}</office:styles><office:automatic-styles>{}</office:automatic-styles><office:master-styles>
<style:master-page style:name="Standard" style:page-layout-name="A"><style:header>{head}</style:header><style:footer>{foot}</style:footer></style:master-page>
<style:master-page style:name="Wide" style:page-layout-name="B"><style:header>{head}</style:header><style:footer>{foot}</style:footer></style:master-page></office:master-styles></office:document-styles>"#,
        layout("A", "21cm", "29.7cm") + &layout("B", "29.7cm", "21cm"),
        head = p("Standard", "Harbour plan"),
        foot = p(
            "Standard",
            "<text:page-number text:select-page=\"current\">1</text:page-number>"
        )
    );
    let bytes = zipped(&[
        ("content.xml", content.as_bytes()),
        ("styles.xml", styles.as_bytes()),
        ("Pictures/quay.png", PNG),
    ]);
    let imported = read(&bytes).unwrap();
    check(&imported);
    let main = &imported.main;
    for part in [
        "#set page(paper: \"a4\", margin: (x: 3cm, y: 2cm), numbering: \"i\", number-align: left, header: [Harbour plan], background: image(\"assets/quay.png\", width: 100%, height: 100%, fit: \"cover\"))",
        "#columns(2, gutter: 2em)[\n\nIn two columns.\n\n]\n\nIn one again.",
        "#set page(flipped: true)\n\nOn its side.",
    ] {
        assert!(main.contains(part), "{part} in {main}");
    }
}

#[test]
fn what_is_known_of_a_file_and_what_was_taken_out() {
    let content = format!(
        "<office:document-content {NAMES}><office:body><office:text><text:tracked-changes><text:changed-region><text:deletion><text:p>Old words</text:p></text:deletion></text:changed-region></text:tracked-changes>{}</office:text></office:body></office:document-content>",
        p("Standard", "It is <text:change text:change-id=\"a\"/>so.")
    );
    let meta = format!(
        "<office:document-meta {NAMES}><office:meta><dc:title>Harbour plan</dc:title><meta:initial-creator>Robin Ashdown</meta:initial-creator></office:meta></office:document-meta>"
    );
    let bytes = zipped(&[
        ("content.xml", content.as_bytes()),
        ("meta.xml", meta.as_bytes()),
    ]);
    let imported = read(&bytes).unwrap();
    check(&imported);
    let main = &imported.main;
    assert!(
        main.starts_with("#set document(title: \"Harbour plan\", author: \"Robin Ashdown\")"),
        "{main}"
    );
    assert!(
        main.contains("It is so.") && !main.contains("Old words"),
        "{main}"
    );
    let told = |words: &str| imported.notes.iter().any(|n| n.contains(words));
    assert!(told("tracked changes"), "{:?}", imported.notes);
}

#[test]
fn files_that_cannot_be_read_say_why() {
    let locked = zipped(&[
        ("content.xml", b"\x01\x02"),
        (
            "META-INF/manifest.xml",
            b"<manifest:manifest><manifest:encryption-data/></manifest:manifest>",
        ),
    ]);
    assert!(read(&locked).unwrap_err().contains("has a password"));
    for bytes in [b"not a zip".to_vec(), zipped(&[("mimetype", b"x")])] {
        assert!(
            read(&bytes)
                .unwrap_err()
                .contains("not a LibreOffice document")
        );
    }
}
