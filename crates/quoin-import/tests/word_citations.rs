// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Zotero, Mendeley, EndNote and Word itself put in a Word file for a
//! citation becomes one of Quoin's, with its work in `references.bib`.

mod common;

use std::io::{Cursor, Write};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{Folder, check};
use quoin_import::{Imported, import};
use zip::write::SimpleFileOptions;

const NAMES: &str =
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="r""#;

/// Imports a file with `body` and `more` parts, and checks it.
#[track_caller]
fn read(body: &str, more: &[(&str, &str)]) -> Imported {
    let main = format!("<w:document {NAMES}><w:body>{body}</w:body></w:document>");
    let styles = format!(
        r#"<w:styles {NAMES}><w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let relations = r#"<Relationships><Relationship Id="s" Type="x/styles" Target="styles.xml"/><Relationship Id="f" Type="x/footnotes" Target="footnotes.xml"/><Relationship Id="c" Type="x/comments" Target="comments.xml"/></Relationships>"#;
    let start = r#"<Relationships><Relationship Id="d" Type="x/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let parts = [
        ("_rels/.rels", start),
        ("word/document.xml", main.as_str()),
        ("word/_rels/document.xml.rels", relations),
        ("word/styles.xml", &styles),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts.iter().chain(more) {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let folder = Folder::new();
    folder.write("report.docx", &zip.finish().unwrap().into_inner());
    let imported = import(&folder.path("report.docx")).unwrap();
    check(&imported);
    imported
}

/// What comes after the settings.
fn text(imported: &Imported) -> String {
    let blocks = imported.main.split("\n\n");
    let blocks: Vec<&str> = blocks.skip_while(|b| b.starts_with("#set ")).collect();
    blocks.join("\n\n").trim_end().to_string()
}

fn works(imported: &Imported) -> &str {
    let file = (imported.files.iter()).find(|(path, _)| path == "references.bib");
    std::str::from_utf8(&file.expect("the works").1).unwrap()
}

fn p(runs: &str) -> String {
    format!("<w:p>{runs}</w:p>")
}

fn h(words: &str) -> String {
    let runs = t(words);
    format!(r#"<w:p><w:pPr><w:pStyle w:val="H1"/></w:pPr>{runs}</w:p>"#)
}

fn t(words: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{words}</w:t></w:r>"#)
}

fn mark(kind: &str) -> String {
    format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// A field, with its instruction in pieces as Word has it.
fn field(instruction: &str, shows: &str) -> String {
    let (a, b) = instruction.split_at(instruction.len() / 2);
    let piece = |s: &str| {
        let s = escaped(s);
        format!(r#"<w:r><w:instrText xml:space="preserve">{s}</w:instrText></w:r>"#)
    };
    [
        mark("begin"),
        piece(&format!(" {a}")),
        piece(&format!("{b} ")),
        mark("separate"),
        t(shows),
        mark("end"),
    ]
    .concat()
}

/// A list of works over two paragraphs, as every manager writes it.
fn list(instruction: &str) -> String {
    let start = format!(
        r#"{}<w:r><w:instrText>{}</w:instrText></w:r>{}"#,
        mark("begin"),
        escaped(instruction),
        mark("separate")
    );
    p(&(start + &t("Lee, C. (2012). Harbours."))) + &p(&(t("Smith, A. (2010).") + &mark("end")))
}

const WALLS: &str = r#"{"id":7,"type":"article-journal","title":"On <i>sea</i> walls & quays","container-title":"Walls","volume":"3","issue":"2","page":"1-9","DOI":"10.1000/walls","URL":"https://example.org/walls","author":[{"family":"Smith","given":"Ann"},{"family":"Jones","given":"Bo"}],"issued":{"date-parts":[["2010",3]]}}"#;
const HARBOURS: &str = r#"{"id":8,"type":"webpage","title":"Harbours","container-title":"Quay news","URL":"https://example.org/harbours","author":[{"literal":"Harbour Office"}],"accessed":{"date-parts":[[2024,5,3]]},"issued":{"date-parts":[[2012]]}}"#;

fn zotero(items: &[(&str, u8, &str)]) -> String {
    let items: Vec<String> = items
        .iter()
        .map(|(data, n, more)| {
            format!(
                r#"{{"id":{n},"uris":["http://zotero.org/users/1/items/{n}"],"itemData":{data}{more}}}"#
            )
        })
        .collect();
    format!(
        r#"ADDIN ZOTERO_ITEM CSL_CITATION {{"citationID":"a1","properties":{{"noteIndex":0}},"citationItems":[{}],"schema":"x"}}"#,
        items.join(",")
    )
}

/// The properties Zotero leaves, in pieces.
fn preferences(style: &str) -> String {
    let said = format!(
        r#"<data data-version="3"><session id="x"/><style id="http://www.zotero.org/styles/{style}" hasBibliography="1"/></data>"#
    );
    let (a, b) = said.split_at(70);
    let one = |n: u8, s: &str| {
        format!(
            r#"<property name="ZOTERO_PREF_{n}"><vt:lpwstr>{}</vt:lpwstr></property>"#,
            escaped(s)
        )
    };
    format!(
        r#"<Properties xmlns:vt="v">{}{}</Properties>"#,
        one(2, b),
        one(1, a)
    )
}

#[test]
fn zoteros_keep_their_works_and_style() {
    let body = [
        p(&[
            t("Walls hold "),
            field(
                &zotero(&[
                    (
                        WALLS,
                        7,
                        r#","locator":"4-5","label":"page","prefix":"see""#,
                    ),
                    (HARBOURS, 8, ""),
                ]),
                "(see Smith &amp; Jones, 2010, pp. 4-5; Harbour Office, 2012)",
            ),
            t(". Smith and Jones "),
            field(
                &zotero(&[(WALLS, 7, r#","locator":"4","suppress-author":true"#)]),
                "(2010, p. 4)",
            ),
            t(" agree."),
        ]
        .concat()),
        h("References"),
        list(r#"ADDIN ZOTERO_BIBL {"uncited":[],"omitted":[],"custom":[]} CSL_BIBLIOGRAPHY"#),
        p(&t("The end.")),
    ]
    .concat();
    let got = read(
        &body,
        &[("docProps/custom.xml", &preferences("apa-6th-edition"))],
    );
    assert_eq!(
        text(&got),
        "Walls hold see #cite(<smith2010>, supplement: [pp. 4-5])#cite(<harbouroffice2012>). Smith and Jones (#cite(<smith2010>, form: \"year\"), p. 4) agree.\n\n= References\n\n#bibliography(\"references.bib\", title: none, style: \"apa\")\n\nThe end."
    );
    let works = works(&got);
    assert_eq!(works.matches("\n@").count() + 1, 2, "{works}");
    for said in ["On sea walls", "10.1000/walls", "2024-05-03", "Quay news"] {
        assert!(works.contains(said), "{said} in {works}");
    }
    assert!(!works.contains("example.org/walls"), "{works}");
    assert_eq!(got.notes, Vec::<String>::new());
}

#[test]
fn a_list_that_says_more_stays() {
    let two = |uncited: &str, second: &str| {
        let list = list(&format!(
            "ADDIN ZOTERO_BIBL {{\"uncited\":[{uncited}],\"omitted\":[]}} CSL_BIBLIOGRAPHY"
        ));
        let cites = [
            field(&zotero(&[(WALLS, 7, "")]), "(Smith, 2010)"),
            field(&zotero(&[(second, 8, "")]), "(Lee, 2012)"),
        ];
        read(&(p(&cites.concat()) + &list), &[])
    };
    // One without a title, as a letter may be.
    let letter = r#"{"id":8,"type":"personal_communication","author":[{"family":"Lee"}]}"#;
    for got in [
        two("", letter),
        two(r#"["http://zotero.org/users/1/items/9"]"#, HARBOURS),
    ] {
        let text = text(&got);
        assert!(text.contains("Lee, C. (2012). Harbours."), "{text}");
        assert!(text.ends_with("style: \"apa\")"), "{text}");
        assert!(
            got.notes.iter().any(|n| n.contains("the old list")),
            "{:?}",
            got.notes
        );
    }
}

#[test]
fn what_cannot_be_read_takes_nothing_with_it() {
    let source = |n: u8, year: &str, month: &str| {
        format!(
            "<b:Source><b:Tag>S{n}</b:Tag><b:SourceType>InternetSite</b:SourceType><b:Title>Work {n}</b:Title><b:Year>{year}</b:Year><b:Month>{month}</b:Month><b:URL>https://example.org/{n}</b:URL><b:DOI>10.1000/{n}</b:DOI></b:Source>"
        )
    };
    let sources = format!(
        r#"<b:Sources StyleName="APA" xmlns:b="b">{}{}{}</b:Sources>"#,
        source(1, "n.d.", ""),
        source(2, "2012", "Spring"),
        source(3, "in press", "")
    );
    let body = p(&field(r"CITATION S1 \m S2 \m S3", "(Work, n.d.)"));
    let got = read(&body, &[("customXml/item1.xml", &sources)]);
    let works = works(&got);
    for n in 1..4 {
        assert!(
            works.contains(&format!("https://example.org/{n}")),
            "{works}"
        );
        assert!(works.contains(&format!("10.1000/{n}")), "{works}");
    }
    assert!(works.contains("date = {2012}"), "{works}");
    let [note] = &got.notes[..] else {
        panic!("{:?}", got.notes);
    };
    assert!(note.contains("“in press” of “Work 3”"), "{note}");
    assert!(note.contains("“Spring 2012” of “Work 2”"), "{note}");
}

#[test]
fn a_list_laid_out_as_a_table_leaves_none() {
    let row = |n: u8| {
        let cell = |words: &str| format!("<w:tc>{}</w:tc>", p(&t(words)));
        format!("<w:tr>{}{}</w:tr>", cell(&format!("[{n}]")), cell("A work"))
    };
    let start =
        mark("begin") + "<w:r><w:instrText> BIBLIOGRAPHY </w:instrText></w:r>" + &mark("separate");
    let table = |first: &str| format!("<w:tbl>{first}{}</w:tbl>", row(2));
    let cite = p(&field("CITATION Smi10", "[1]"));
    let outside = p(&start) + &table(&row(1)) + &p(&mark("end"));
    let inside = table(&format!(
        "<w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
        p(&(start + &t("[1]"))),
        p(&t("A work"))
    )) + &p(&mark("end"));
    for list in [outside, inside] {
        let got = read(
            &(cite.clone() + &list + &p(&t("After."))),
            &[("customXml/item1.xml", SOURCES)],
        );
        assert_eq!(
            text(&got),
            "#cite(<smith2010>)\n\n#bibliography(\"references.bib\", title: none, style: \"apa\", full: true)\n\nAfter."
        );
    }
}

#[test]
fn a_style_quoin_lacks_is_said() {
    let body = p(&field(&zotero(&[(WALLS, 7, "")]), "[1]"));
    let got = read(
        &body,
        &[("docProps/custom.xml", &preferences("our-own-house"))],
    );
    assert_eq!(
        text(&got),
        "#cite(<smith2010>)\n\n#bibliography(\"references.bib\", style: \"ieee\")"
    );
    assert!(got.notes[0].contains("our-own-house"), "{:?}", got.notes);
}

#[test]
fn a_list_in_a_table_goes_to_the_end() {
    let cell = list("ADDIN ZOTERO_BIBL {} CSL_BIBLIOGRAPHY");
    let body = p(&field(&zotero(&[(WALLS, 7, "")]), "(Smith, 2010)"))
        + &format!(
            "<w:tbl><w:tr><w:tc>{cell}</w:tc><w:tc>{}</w:tc></w:tr></w:tbl>",
            p(&t("Beside"))
        );
    let got = text(&read(&body, &[]));
    assert!(got.contains("[Beside]"), "{got}");
    assert!(
        got.ends_with("\n\n#bibliography(\"references.bib\", style: \"apa\")"),
        "{got}"
    );
}

#[test]
fn citations_in_notes_are_not_notes_in_notes() {
    let note = |id: u8, runs: &str| format!(r#"<w:footnote w:id="{id}">{}</w:footnote>"#, p(runs));
    let notes = format!(
        "<w:footnotes {NAMES}>{}{}</w:footnotes>",
        note(
            1,
            &(field(
                &zotero(&[(WALLS, 7, r#","locator":"4""#)]),
                "Smith and Jones, On Sea Walls, 4"
            ) + &t("."))
        ),
        note(
            2,
            &(t("But see ")
                + &field(
                    &zotero(&[(HARBOURS, 8, r#","locator":"2","label":"chapter""#)]),
                    "Harbour Office"
                )
                + &t("."))
        ),
    );
    let at = |id: u8| format!(r#"<w:r><w:footnoteReference w:id="{id}"/></w:r>"#);
    let body = p(&[t("Walls hold."), at(1), t(" Quays too."), at(2)].concat());
    let parts = |style: &str| {
        [
            ("word/footnotes.xml", notes.clone()),
            ("docProps/custom.xml", preferences(style)),
        ]
    };
    let read_in = |style: &str| {
        let parts = parts(style);
        let parts: Vec<(&str, &str)> = parts.iter().map(|(n, t)| (*n, t.as_str())).collect();
        text(&read(&body, &parts))
    };
    assert_eq!(
        read_in("chicago-fullnote-bibliography"),
        "Walls hold.#cite(<smith2010>, supplement: [p. 4]) Quays too.#footnote[But see #cite(<harbouroffice2012>, form: \"full\"), ch. 2.]\n\n#bibliography(\"references.bib\", style: \"chicago-notes\")"
    );
    let by_year = read_in("apa");
    assert!(
        by_year.starts_with(
            "Walls hold.#footnote[#cite(<smith2010>, supplement: [p. 4]).] Quays too.#footnote[But see #cite("
        ),
        "{by_year}"
    );
}

#[test]
fn mendeleys_are_read_from_fields_and_controls() {
    let json = |n: u8, data: &str| {
        format!(
            r#"{{"citationItems":[{{"id":"ITEM-{n}","itemData":{data},"uris":["http://www.mendeley.com/documents/?uuid={n}"]}}],"mendeley":{{"formattedCitation":"x"}},"properties":{{"noteIndex":0}}}}"#
        )
    };
    let desktop = p(&field(
        &format!("ADDIN CSL_CITATION {}", json(1, WALLS)),
        "(Smith &amp; Jones, 2010)",
    )) + &list("ADDIN Mendeley Bibliography CSL_BIBLIOGRAPHY ");
    let custom = r#"<Properties xmlns:vt="v"><property name="Mendeley Citation Style_1"><vt:lpwstr>http://www.zotero.org/styles/harvard1</vt:lpwstr></property></Properties>"#;
    let got = read(&desktop, &[("docProps/custom.xml", custom)]);
    let style = "harvard-cite-them-right";
    assert_eq!(
        text(&got),
        format!(
            "#cite(<smith2010>)\n\n#bibliography(\"references.bib\", title: none, style: \"{style}\")"
        )
    );

    let early = format!(
        "ADDIN Mendeley Citation{{0b1-2}} CSL_CITATION {}",
        json(1, WALLS)
    );
    let got = text(&read(&p(&field(&early, "[1]")), &[]));
    assert!(got.starts_with("#cite(<smith2010>)\n"), "{got}");

    let control = |tag: &str, inside: &str| {
        format!(
            r#"<w:sdt><w:sdtPr><w:tag w:val="{tag}"/></w:sdtPr><w:sdtContent>{inside}</w:sdtContent></w:sdt>"#
        )
    };
    let tag = format!("MENDELEY_CITATION_v3_{}", STANDARD.encode(json(1, WALLS)));
    let cite = [
        p(&[t("Walls "), control(&tag, &t("[1]")), t(" hold.")].concat()),
        control("MENDELEY_BIBLIOGRAPHY", &p(&t("[1] A. Smith"))),
    ]
    .concat();
    assert_eq!(
        text(&read(&cite, &[])),
        "Walls #cite(<smith2010>) hold.\n\n#bibliography(\"references.bib\", title: none, style: \"ieee\")"
    );
}

const ENDNOTE: &str = r#"<EndNote><Cite><Author>Smith</Author><Year>2010</Year><RecNum>12</RecNum><Pages>4</Pages><DisplayText>(Smith, 2010)</DisplayText><record><rec-number>12</rec-number><foreign-keys><key app="EN" db-id="lib" timestamp="1">12</key></foreign-keys><ref-type name="Book">6</ref-type><contributors><authors><author>Smith, Ann</author><author>Harbour Office,</author></authors></contributors><titles><title><style face="normal">Sea </style><style face="italic">walls</style></title></titles><edition>2nd</edition><dates><year>2010</year></dates><publisher>Quay Press</publisher></record></Cite></EndNote>"#;

#[test]
fn endnotes_are_read_from_the_field_or_beside_it() {
    let settings = format!(
        r#"<w:settings {NAMES}><w:docVars><w:docVar w:name="EN.Layout" w:val="{}"/></w:docVars></w:settings>"#,
        escaped("<ENLayout><Style>APA 7th</Style></ENLayout>")
    );
    let inside = p(&field(&format!("ADDIN EN.CITE {ENDNOTE}"), "(Smith, 2010)"));
    // A long one is in the data of the field, and of another inside it.
    let data = STANDARD.encode(ENDNOTE);
    let begin = format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"><w:fldData xml:space="preserve">{data}
</w:fldData></w:fldChar></w:r>"#
    );
    let instruction = |s: &str| format!("<w:r><w:instrText> {s} </w:instrText></w:r>");
    let beside = p(&[
        &begin,
        &instruction("ADDIN EN.CITE"),
        &begin,
        &instruction("ADDIN EN.CITE.DATA"),
        &mark("end"),
        &mark("separate"),
        &t("(Smith, 2010)"),
        &mark("end"),
    ]
    .map(String::as_str)
    .concat());
    for body in [inside, beside] {
        let got = read(
            &(body + &list("ADDIN EN.REFLIST")),
            &[("word/settings.xml", &settings)],
        );
        assert_eq!(
            text(&got),
            "#cite(<smith2010>, supplement: [p. 4])\n\n#bibliography(\"references.bib\", title: none, style: \"apa\")"
        );
        let works = works(&got);
        for said in ["{Sea walls}", "Quay Press", "{Smith}, Ann", "{2}"] {
            assert!(works.contains(said), "{said} in {works}");
        }
        assert_eq!(got.notes, Vec::<String>::new());
    }
}

#[test]
fn endnotes_authors_stay_in_the_sentence() {
    let cite = ENDNOTE.replace("<Cite>", "<Cite AuthorYear=\"1\">");
    let body = p(&[
        t("As "),
        field(&format!("ADDIN EN.CITE {cite}"), "Smith (2010)"),
        t(" shows."),
    ]
    .concat());
    let settings = format!(
        r#"<w:settings {NAMES}><w:docVars><w:docVar w:name="EN.Layout" w:val="{}"/></w:docVars></w:settings>"#,
        escaped("<ENLayout><Style>Nature</Style></ENLayout>")
    );
    let got = read(&body, &[("word/settings.xml", &settings)]);
    assert_eq!(
        text(&got),
        "As #cite(<smith2010>, form: \"prose\", supplement: [p. 4]) shows.\n\n#bibliography(\"references.bib\", style: \"nature\")"
    );
    assert_eq!(got.notes, Vec::<String>::new());
}

const SOURCES: &str = r#"<b:Sources SelectedStyle="\APASixthEditionOfficeOnline.xsl" StyleName="APA" xmlns:b="b"><b:Source><b:Tag>Smi10</b:Tag><b:SourceType>JournalArticle</b:SourceType><b:Author><b:Author><b:NameList><b:Person><b:Last>Smith</b:Last><b:First>Ann</b:First></b:Person></b:NameList></b:Author></b:Author><b:Title>Sea walls</b:Title><b:JournalName>Walls</b:JournalName><b:Year>2010</b:Year><b:Pages>1-9</b:Pages></b:Source><b:Source><b:Tag>Off12</b:Tag><b:SourceType>InternetSite</b:SourceType><b:Author><b:Author><b:Corporate>Harbour Office</b:Corporate></b:Author></b:Author><b:Title>Harbours</b:Title><b:Year>2012</b:Year><b:Month>May</b:Month><b:Day>3</b:Day><b:URL>https://example.org/harbours</b:URL><b:YearAccessed>2024</b:YearAccessed><b:MonthAccessed>June</b:MonthAccessed><b:DayAccessed>1</b:DayAccessed></b:Source><b:Source><b:Tag>Lee</b:Tag><b:SourceType>Book</b:SourceType><b:Title>Not cited</b:Title><b:Year>n.d.</b:Year></b:Source></b:Sources>"#;

#[test]
fn words_own_lists_all_it_has() {
    let body = [
        p(&[
            t("Walls hold "),
            field(
                r"CITATION Smi10 \p 4 \l 2057  \m Off12",
                "(Smith, 2010, p. 4; Harbour Office, 2012)",
            ),
            t(". Smith "),
            field(r"CITATION Smi10 \n \l 2057", "(2010)"),
            t("."),
        ]
        .concat()),
        list("BIBLIOGRAPHY"),
    ]
    .concat();
    let got = read(&body, &[("customXml/item1.xml", SOURCES)]);
    assert_eq!(
        text(&got),
        "Walls hold #cite(<smith2010>, supplement: [p. 4])#cite(<harbouroffice2012>). Smith (#cite(<smith2010>, form: \"year\")).\n\n#bibliography(\"references.bib\", title: none, style: \"apa\", full: true)"
    );
    let works = works(&got);
    for said in ["Not cited", "2012-05-03", "2024-06-01", "1--9"] {
        assert!(works.contains(said), "{said} in {works}");
    }
}

#[test]
fn what_cannot_be_read_stays_as_words() {
    let body = p(&[
        field(r"CITATION Gone \l 2057", "(Smith, 2010)"),
        field(
            "ADDIN ZOTERO_ITEM CSL_CITATION {\"citationItems\":[{\"id\":1",
            "(Lee)",
        ),
        field("ADDIN EN.CITE <EndNote><Cite></EndNote>", "(Kay)"),
    ]
    .concat())
        + &list("ADDIN ZOTERO_BIBL {} CSL_BIBLIOGRAPHY");
    let got = read(&body, &[]);
    assert_eq!(
        text(&got),
        "(Smith, 2010)(Lee)(Kay)\n\nLee, C. (2012). Harbours.\n\nSmith, A. (2010)."
    );
    assert_eq!(got.notes.len(), 1, "{:?}", got.notes);
    assert!(got.files.is_empty());
}

#[test]
fn comments_on_a_citation_stay_on_it() {
    let range = |kind: &str| format!(r#"<w:commentRange{kind} w:id="0"/>"#);
    let body = p(&[
        t("Walls "),
        range("Start"),
        field(&zotero(&[(WALLS, 7, "")]), "(Smith &amp; Jones, 2010)"),
        range("End"),
        t(" hold."),
    ]
    .concat());
    let comments = format!(
        r#"<w:comments {NAMES}><w:comment w:id="0" w:author="Kay">{}</w:comment></w:comments>"#,
        p(&t("Is this right?"))
    );
    let got = read(&body, &[("word/comments.xml", &comments)]);
    let at = got.comments[0].at.clone().expect("a place");
    assert_eq!(&got.main[at], "#cite(<smith2010>)");
}
