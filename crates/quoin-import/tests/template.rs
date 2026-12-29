// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Word file becomes a template that compiles and looks as it did (#312).

mod common;

use std::io::{Cursor, Write};

use common::Folder;
use quoin_compile::{Compiler, ExportFormat, Level, Location, PdfKind};
use quoin_import::{Template, template};
use zip::write::SimpleFileOptions;

const NAMES: &str = r#"xmlns:w="w" xmlns:r="r" xmlns:wp="wp" xmlns:a="a" xmlns:pic="pic" xmlns:v="v" xmlns:mc="mc" xmlns:wps="wps" xmlns:wpg="wpg""#;

/// One dark dot.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde, 0, 0, 0, 0x0c, b'I', b'D', b'A', b'T',
    0x08, 0xd7, 0x63, 0x60, 0x60, 0x60, 0, 0, 0, 4, 0, 1, 0x27, 0x34, 0x27, 0x0a, 0, 0, 0, 0, b'I',
    b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
];

const THEME: &str = r#"<a:theme xmlns:a="a"><a:themeElements>
<a:clrScheme name="Harbour"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="0B5394"/></a:accent1><a:accent2><a:srgbClr val="E69138"/></a:accent2><a:hlink><a:srgbClr val="1155CC"/></a:hlink></a:clrScheme>
<a:fontScheme name="Harbour"><a:majorFont><a:latin typeface="Source Sans 3"/></a:majorFont><a:minorFont><a:latin typeface="Source Serif 4"/></a:minorFont></a:fontScheme>
</a:themeElements></a:theme>"#;

const STYLES: &str = r#"
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi"/><w:sz w:val="22"/><w:lang w:val="en-GB"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="1" w:color="E69138"/></w:pBdr><w:spacing w:before="240" w:after="120"/></w:pPr><w:rPr><w:rFonts w:asciiTheme="majorHAnsi"/><w:b/><w:color w:val="0B5394" w:themeColor="accent1"/><w:sz w:val="36"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/><w:basedOn w:val="H1"/><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:caps/><w:color w:val="E69138"/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:rPr><w:sz w:val="56"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/><w:pPr><w:tabs><w:tab w:val="center" w:pos="4513"/><w:tab w:val="right" w:pos="9026"/></w:tabs><w:spacing w:after="0"/></w:pPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Key"><w:name w:val="Key message"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:fill="DDEEFF"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Gone"><w:name w:val="Old one"/><w:semiHidden/><w:rPr><w:b/></w:rPr></w:style>
"#;

fn field(code: &str, shown: &str) -> String {
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    )
}

fn anchored(across: &str, up: &str, inside: &str) -> String {
    format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor><wp:positionH {across}</wp:positionH><wp:positionV {up}</wp:positionV><wp:extent cx="1270000" cy="635000"/><wp:docPr id="1" name="Logo" descr="The Harbour Trust"/><a:graphic><a:graphicData uri="x">{inside}</a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>"#
    )
}

const PICTURE: &str = r#"<pic:pic><pic:blipFill><a:blip r:embed="logo"/></pic:blipFill></pic:pic>"#;

struct Word {
    body: String,
    header: String,
    first: String,
    even: String,
    footer: String,
    section: String,
    /// Added to the styles.
    styles: String,
    name: &'static str,
}

impl Default for Word {
    fn default() -> Self {
        Self {
            body: String::new(),
            header: String::new(),
            first: String::new(),
            even: String::new(),
            footer: String::new(),
            section: r#"<w:headerReference w:type="default" r:id="head"/><w:footerReference w:type="default" r:id="foot"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1701" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708"/>"#.into(),
            styles: String::new(),
            name: "House style",
        }
    }
}

impl Word {
    fn made(&self) -> Template {
        let relations = r#"<Relationships>
<Relationship Id="s" Type="x/styles" Target="styles.xml"/><Relationship Id="t" Type="x/theme" Target="theme/theme1.xml"/>
<Relationship Id="head" Type="x/header" Target="header1.xml"/><Relationship Id="first" Type="x/header" Target="header2.xml"/><Relationship Id="even" Type="x/header" Target="header3.xml"/><Relationship Id="set" Type="x/settings" Target="settings.xml"/>
<Relationship Id="foot" Type="x/footer" Target="footer1.xml"/><Relationship Id="logo" Type="x/image" Target="media/logo.png"/></Relationships>"#;
        let part = |root: &str, inside: &str| format!("<w:{root} {NAMES}>{inside}</w:{root}>");
        let section = format!("<w:sectPr>{}</w:sectPr>", self.section);
        let parts: Vec<(&str, Vec<u8>)> = vec![
            (
                "word/document.xml",
                part(
                    "document",
                    &format!("<w:body>{}{section}</w:body>", self.body),
                )
                .into(),
            ),
            ("word/_rels/document.xml.rels", relations.into()),
            (
                "word/styles.xml",
                part("styles", &format!("{STYLES}{}", self.styles)).into(),
            ),
            (
                "word/settings.xml",
                part(
                    "settings",
                    if self.even.is_empty() {
                        ""
                    } else {
                        "<w:evenAndOddHeaders/>"
                    },
                )
                .into(),
            ),
            ("word/theme/theme1.xml", THEME.into()),
            ("word/header1.xml", part("hdr", &self.header).into()),
            ("word/header2.xml", part("hdr", &self.first).into()),
            ("word/header3.xml", part("hdr", &self.even).into()),
            ("word/footer1.xml", part("ftr", &self.footer).into()),
            ("word/_rels/header1.xml.rels", relations.into()),
            ("word/_rels/header2.xml.rels", relations.into()),
            ("word/media/logo.png", PNG.into()),
        ];
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in parts {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        let folder = Folder::new();
        let name = format!("{}.dotx", self.name);
        folder.write(&name, &zip.finish().unwrap().into_inner());
        template(&folder.path(&name), "House style").unwrap()
    }
}

fn text(made: &Template, name: &str) -> String {
    let file = made.files.iter().find(|(n, _)| n == name);
    String::from_utf8(file.unwrap_or_else(|| panic!("no {name}")).1.clone()).unwrap()
}

/// The template filled in, which compiles without a word of complaint and
/// makes a PDF that a screen reader can use.
#[track_caller]
fn pages(made: &Template, look: impl Fn(String) -> String) -> Vec<String> {
    pages_with(made, look, "")
}

/// The same, with `check` in the writing on the second page.
#[track_caller]
fn pages_with(made: &Template, look: impl Fn(String) -> String, check: &str) -> Vec<String> {
    let folder = Folder::new();
    for (path, bytes) in &made.files {
        folder.write(path, bytes);
    }
    folder.write(
        "template/look.toml",
        look(text(made, "template/look.toml")).as_bytes(),
    );
    let kit = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/starters/kit.typ"
    );
    folder.write("template/kit.typ", &std::fs::read(kit).unwrap());
    let main = text(made, "main.typ")
        .replace("#slot(\"title\")\n", "#slot(\"title\")\n\nHarbour safety\n")
        .replace(
            "Write here.",
            &format!("Write here.\n#pagebreak()\n{check}\nAnd on."),
        );
    folder.write("main.typ", main.as_bytes());
    let location = Location::find(&folder.path("")).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let compiled = compiler.compile(&Default::default());
    let said: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| matches!(d.severity, Level::Error | Level::Warning))
        .map(|d| &d.message)
        .collect();
    assert!(
        said.is_empty(),
        "{said:?} in\n{}",
        text(made, "template/lib.typ")
    );
    let accessible = ExportFormat::Pdf {
        standard: Some(PdfKind::Ua1),
    };
    for format in [accessible, ExportFormat::Docx, ExportFormat::Html] {
        assert!(compiler.export(&format).is_ok(), "{format:?}");
    }
    let pages = compiled.pages.unwrap();
    pages.into_iter().map(|p| p.svg.unwrap()).collect()
}

#[test]
fn the_look_is_read_from_the_styles_and_the_theme() {
    let made = Word::default().made();
    let look = text(&made, "template/look.toml");
    for line in [
        "text = \"#000000\"",
        "headings = \"#0b5394\"",
        "heading-2 = \"#e69138\"",
        "accent = \"#1155cc\"",
        "body = \"Source Serif 4\"",
        "headings = \"Source Sans 3\"",
        "size = 10",
        "spacing = 8",
        "title = 28",
        "level-1 = 18",
        "level-2 = 13",
        "paper = \"a4\"",
        "top = 30",
        "left = 25.4",
        "columns = 1",
        "numbers = false",
    ] {
        assert!(look.lines().any(|l| l == line), "{line} in\n{look}");
    }
    let lib = text(&made, "template/lib.typ");
    assert!(
        lib.contains("show heading.where(level: 1): set block(")
            && lib.contains("stroke: (bottom: 1pt + rgb(\"#e69138\"))"),
        "{lib}"
    );
    assert!(lib.contains("show heading.where(level: 2): set align(center)"));
    assert!(lib.contains("show heading.where(level: 2): upper"));
    assert_eq!(made.fonts, ["Source Serif 4", "Source Sans 3"]);
    assert_eq!(made.notes, Vec::<String>::new());

    // Its own styles, but not one that Word hides.
    let styles = text(&made, "quoin-styles.typ");
    assert!(
        styles.contains("#let key-message(body)") && !styles.contains("old-one"),
        "{styles}"
    );
    assert!(text(&made, "main.typ").contains("#import \"/quoin-styles.typ\": key-message\n"));
    pages(&made, |l| l);
}

#[test]
fn headers_and_footers_keep_their_places_and_count_pages() {
    let word = Word {
        header: format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr><w:r><w:t>A "quote" \ #panic[x]</w:t></w:r><w:r><w:tab/></w:r><w:r><w:tab/></w:r>{}{}</w:p>"#,
            field("STYLEREF  \"Heading 1\"", "Old words"),
            anchored(
                r#"relativeFrom="page"><wp:posOffset>127000</wp:posOffset>"#,
                r#"relativeFrom="page"><wp:posOffset>254000</wp:posOffset>"#,
                PICTURE
            )
        ),
        footer: format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr><w:r><w:t>The Trust</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t xml:space="preserve">Page </w:t></w:r>{}<w:r><w:t xml:space="preserve"> of </w:t></w:r>{}</w:p>"#,
            field("PAGE \\* MERGEFORMAT", "7"),
            field("NUMPAGES", "12")
        ),
        ..Word::default()
    };
    let made = word.made();
    let lib = text(&made, "template/lib.typ");
    // Words are strings, whatever is in them.
    assert!(lib.contains(r##""A \"quote\" \\ #panic[x]""##), "{lib}");
    assert!(
        !lib.contains("Old words") && !lib.contains("\"7\"") && !lib.contains("\"12\""),
        "{lib}"
    );
    assert!(lib.contains(r#"place(top + left, dx: 10pt, dy: 20pt, image("assets/logo.png", width: 100pt, height: 50pt, fit: "stretch", alt: "The Harbour Trust"))"#), "{lib}");
    assert!(
        made.files
            .iter()
            .any(|(n, b)| n == "template/assets/logo.png" && b == PNG)
    );
    assert!(text(&made, "template/look.toml").contains("numbers = true\n"));

    let with = pages(&made, |l| l);
    // The tick in the template editor takes the whole of "Page 1 of 2" away.
    let without = pages(&made, |l| l.replace("numbers = true", "numbers = false"));
    assert_eq!(with.len(), without.len());
    assert!(with.iter().zip(&without).all(|(a, b)| a.len() > b.len()));
}

#[test]
fn a_first_page_has_its_own_header() {
    let shape = r#"<wps:wsp><wps:spPr><a:prstGeom prst="rect"/><a:solidFill><a:schemeClr val="accent2"><a:lumMod val="50000"/></a:schemeClr></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>1 Quay Street</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr anchor="ctr"/></wps:wsp>"#;
    let word = Word {
        header: "<w:p><w:r><w:t>On the rest</w:t></w:r></w:p>".into(),
        first: format!(
            "<w:p>{}</w:p>",
            anchored(
                r#"relativeFrom="margin"><wp:align>right</wp:align>"#,
                r#"relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset>"#,
                shape
            )
        ),
        section: format!(
            r#"<w:headerReference w:type="first" r:id="first"/><w:titlePg/>{}"#,
            Word::default().section
        ),
        ..Word::default()
    };
    let made = word.made();
    let lib = text(&made, "template/lib.typ");
    // At the right margin, 100 points wide on writing of 451.3.
    assert!(
        lib.contains(
            "place(left, dx: 351.3pt, dy: 0pt, block(width: 100pt, height: 50pt, fill: rgb(\"#"
        ),
        "{lib}"
    );
    assert!(
        lib.contains("align(horizon, {") && lib.contains("\"1 Quay Street\""),
        "{lib}"
    );
    assert!(
        lib.contains("header: (rest: header, first: first-header, even: header)"),
        "{lib}"
    );
    let pages = pages(&made, |l| l);
    assert!(pages[0] != pages[1]);
}

#[test]
fn a_letterhead_in_a_table_and_a_logo_above_the_words() {
    let cell = |width: &str, more: &str, inside: &str| {
        format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}"/>{more}</w:tcPr>{inside}</w:tc>"#)
    };
    let word = Word {
        header: format!(
            r#"<w:tbl><w:tblPr><w:tblBorders><w:bottom w:val="single" w:sz="12" w:color="0B5394"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6026"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl><w:p/>"#,
            cell(
                "3000",
                r#"<w:vMerge w:val="restart"/>"#,
                "<w:p><w:r><w:t>The Trust</w:t></w:r></w:p>"
            ),
            cell(
                "6026",
                r#"<w:shd w:val="clear" w:fill="F3F3F3"/>"#,
                r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>1 Quay Street</w:t></w:r></w:p>"#
            ),
            cell("3000", "<w:vMerge/>", "<w:p/>"),
            cell("6026", "", "<w:p><w:r><w:t>Port Town</w:t></w:r></w:p>"),
        ),
        body: format!(
            "<w:p>{}</w:p><w:p><w:r><w:t>Dear friend</w:t></w:r></w:p>",
            anchored(
                r#"relativeFrom="column"><wp:posOffset>0</wp:posOffset>"#,
                r#"relativeFrom="page"><wp:posOffset>127000</wp:posOffset>"#,
                PICTURE
            )
        ),
        ..Word::default()
    };
    let made = word.made();
    let lib = text(&made, "template/lib.typ");
    // As wide as the writing, so it stays so when the margins change.
    assert!(lib.contains("columns: (150fr, 301.3fr,)"), "{lib}");
    assert!(
        lib.contains(
            "grid.cell(x: 0, y: 0, rowspan: 2, stroke: (bottom: 1.5pt + rgb(\"#0b5394\"))"
        ),
        "{lib}"
    );
    assert!(
        lib.contains("fill: rgb(\"#f3f3f3\")") && lib.contains("set align(right)"),
        "{lib}"
    );
    assert!(
        lib.contains("let first-behind = {\n    place(top + left, dx: 72pt, dy: 10pt, image("),
        "{lib}"
    );
    assert!(!lib.contains("Dear friend"));
    assert_eq!(
        made.notes,
        [
            "The writing in the file is not in the template. To bring it into a document, choose Import."
        ]
    );
    pages(&made, |l| l);
}

fn words(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

#[test]
fn fields_that_stay_as_they_were_are_said() {
    let word = Word {
        header: format!(
            "<w:p>{}{}{}</w:p>",
            field("DATE \\@ \"d MMMM yyyy\"", "3 May 2019"),
            field("STYLEREF \"Heading 2\"", "Tides"),
            field("HYPERLINK \"https://example.org\"", "example.org")
        ),
        footer: r#"<w:p><w:fldSimple w:instr=" FILENAME "><w:r><w:t>house.dotx</w:t></w:r></w:fldSimple></w:p>"#.into(),
        ..Word::default()
    };
    let made = word.made();
    assert_eq!(
        made.notes,
        [
            "Text that Word works out for itself (dates, headings and file names) is kept as it last read, and no longer updates."
        ]
    );
    pages(&made, |l| l);
}

#[test]
fn a_logo_beside_the_first_words_is_kept_without_them() {
    let inline = format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="254000" cy="254000"/><wp:docPr id="2" name="Mark" descr="A mark"/><a:graphic><a:graphicData uri="x">{PICTURE}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    );
    let beside = anchored(
        r#"relativeFrom="column"><wp:posOffset>0</wp:posOffset>"#,
        r#"relativeFrom="paragraph"><wp:posOffset>127000</wp:posOffset>"#,
        PICTURE,
    )
    .replace("<wp:docPr", "<wp:wrapSquare/><wp:docPr");
    // The words and the date in them stay behind, so there is no word of it.
    let first = |drawing: &str| Word {
        body: format!(
            "<w:p>{drawing}<w:r><w:t>Dear friend</w:t></w:r>{}</w:p>",
            field("DATE", "3 May 2019")
        ),
        ..Word::default()
    };
    for (drawing, there) in [
        (inline, "box(image(\"assets/logo.png\", width: 20pt"),
        // The writing starts below it, as it cannot go round.
        (
            beside,
            "block(width: 100%, height: 60pt, above: 0pt, below: 0pt, {\n",
        ),
    ] {
        let made = first(&drawing).made();
        let lib = text(&made, "template/lib.typ");
        assert!(lib.contains(there) && lib.contains("image("), "{lib}");
        assert!(
            !lib.contains("Dear friend") && !lib.contains("2019"),
            "{lib}"
        );
        assert_eq!(made.notes.len(), 1, "{:?}", made.notes);
        pages(&made, |l| l);
    }
}

#[test]
fn a_high_header_never_covers_the_writing() {
    let long = words(&"The Harbour Trust, 1 Quay Street, Port Town. ".repeat(12));
    let high = words("The Harbour Trust").repeat(12);
    let of = |kinds: &str, page: &str| {
        format!(
            r#"{kinds}{page}<w:pgMar w:top="720" w:right="1134" w:bottom="1134" w:left="1134" w:header="400" w:footer="400"/>"#
        )
    };
    let head =
        |kind: &str, id: &str| format!(r#"<w:headerReference w:type="{kind}" r:id="{id}"/>"#);
    let a4 = r#"<w:pgSz w:w="11906" w:h="16838"/>"#;
    // How far down the page something is, in points.
    let between = |what: &str, least: u32, most: u32| {
        format!(
            "#context if target() == \"paged\" {{ let y = {what}.position().y; assert(y > {least}pt and y < {most}pt, message: repr(y)) }}"
        )
    };

    // Lines of it wrap by the paper there is, not by A4: nine and four.
    for (page, least, most) in [
        (r#"<w:pgSz w:w="8391" w:h="11906"/>"#, 130, 160),
        (
            r#"<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/>"#,
            60,
            90,
        ),
    ] {
        let made = Word {
            header: long.clone(),
            section: of(&head("default", "head"), page),
            ..Word::default()
        }
        .made();
        let check = between("here()", least, most);
        pages_with(&made, |l| l, &check);
    }

    // On left-hand pages alone.
    let made = Word {
        header: words("On the right"),
        even: high.clone(),
        section: of(&(head("default", "head") + &head("even", "even")), a4),
        ..Word::default()
    }
    .made();
    pages_with(&made, |l| l, &between("here()", 200, 400));

    // On the first page alone, with the title across two columns.
    let made = Word {
        header: words("On the rest"),
        first: high,
        section: of(&(head("default", "head") + &head("first", "first")), a4)
            + r#"<w:cols w:num="2"/><w:titlePg/>"#,
        ..Word::default()
    }
    .made();
    let title = between("query(title).first().location()", 200, 400);
    pages_with(&made, |l| l, &title);
}

#[test]
fn names_from_the_file_do_no_harm() {
    let style = |id: &str, next: &str| {
        format!(
            r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="{id}"><w:name w:val="{id}"/><w:basedOn w:val="Normal"/><w:next w:val="{next}"/><w:rPr><w:b/></w:rPr></w:style>"#
        )
    };
    let made = Word {
        header: words("On every page"),
        styles: style("House", "Slot") + &style("Slot", "Normal"),
        // Typst takes these two as the ends of lines.
        name: "House\u{2028}#panic(1)\u{2029}#panic(2)",
        ..Word::default()
    }
    .made();
    // The template's own functions are not hidden by the styles.
    assert!(
        text(&made, "main.typ")
            .contains("#import \"/quoin-styles.typ\": key-message, style-house, style-slot\n")
    );
    // What comes after each comes with it (#520).
    let styles = text(&made, "quoin-styles.typ");
    let next: Vec<&str> = (styles.lines())
        .map(|l| l.split_once("// next: ").map_or("", |l| l.1))
        .collect();
    assert_eq!(
        next[next.len() - 3..],
        ["", "style-slot", "none"],
        "{styles}"
    );
    let lib = text(&made, "template/lib.typ");
    assert!(
        lib.starts_with("// Made by Quoin from House #panic(1) #panic(2).dotx. "),
        "{lib}"
    );
    pages(&made, |l| l);
}

#[test]
fn what_is_left_out_is_said() {
    let word = Word {
        header: r#"<w:p><w:r><w:pict><v:shape><v:textpath string="DRAFT"/></v:shape></w:pict></w:r></w:p>"#.into(),
        section: r#"<w:headerReference w:type="default" r:id="head"/><w:pgSz w:w="8000" w:h="5000" w:orient="landscape"/><w:cols w:num="2"/>"#.into(),
        ..Word::default()
    };
    let made = word.made();
    assert_eq!(made.notes, ["The watermark “DRAFT” was left out."]);
    // No paper has this size, so the template says it.
    let look = text(&made, "template/look.toml");
    assert!(
        !look.contains("paper") && look.contains("columns = 2"),
        "{look}"
    );
    assert!(text(&made, "template/lib.typ").contains("width: 14.11cm"));
    pages(&made, |l| l);
}

#[test]
fn other_files_are_refused() {
    let folder = Folder::new();
    folder.write("a.dotx", b"not a zip");
    assert!(
        template(&folder.path("a.dotx"), "A")
            .unwrap_err()
            .contains("not a Word document")
    );
    folder.write("b.dotx", &[0xd0, 0xcf, 0x11, 0xe0, 0]);
    assert!(
        template(&folder.path("b.dotx"), "B")
            .unwrap_err()
            .contains("password")
    );
}
