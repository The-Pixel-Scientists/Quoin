// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture as large as the page, behind its words, comes in as Quoin's own
//! (issue #471).

mod common;

use std::io::Write;

use common::{Folder, check};
use quoin_import::{Imported, import};
use zip::write::SimpleFileOptions;

const NAMES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml""#;

/// One dark dot.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xde, 0, 0, 0, 0x0c, b'I', b'D', b'A', b'T',
    0x08, 0xd7, 0x63, 0x60, 0x60, 0x60, 0, 0, 0, 4, 0, 1, 0x27, 0x34, 0x27, 0x0a, 0, 0, 0, 0, b'I',
    b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
];

const ALL: &str = "image(\"assets/paper.png\", width: 100%, height: 100%, fit: \"cover\")";

/// The line that sets the page, and the notes.
fn page(imported: Imported) -> (String, Vec<String>) {
    check(&imported);
    let page = imported.main.lines().find(|l| l.starts_with("#set page("));
    (page.unwrap_or_default().to_string(), imported.notes)
}

/// A Word document on A4 with these headers: where each is used, and what is
/// in its one paragraph. `rId1` is the picture.
fn word(headers: &[(&str, &str)]) -> (String, Vec<String>) {
    let folder = Folder::new();
    let file = std::fs::File::create(folder.path("paper.docx")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let mut put = |name: &str, bytes: &[u8]| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    };
    let relation = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{target}"/>"#)
    };
    let relations = |all: &str| format!("<Relationships>{all}</Relationships>");
    let main = relation("d", "officeDocument", "word/document.xml");
    put("_rels/.rels", relations(&main).as_bytes());
    put("word/media/paper.png", PNG);
    let (mut links, mut section) = (String::new(), String::new());
    for (used, inside) in headers {
        let text = format!("<w:hdr {NAMES}><w:p>{inside}</w:p></w:hdr>");
        put(&format!("word/{used}.xml"), text.as_bytes());
        // Its own names for its pictures, not those of the document.
        let own = relations(&relation("rId1", "image", "media/paper.png"));
        put(&format!("word/_rels/{used}.xml.rels"), own.as_bytes());
        links += &relation(used, "header", &format!("{used}.xml"));
        section += &format!(r#"<w:headerReference w:type="{used}" r:id="{used}"/>"#);
        if *used == "first" {
            section += "<w:titlePg/>";
        }
    }
    put("word/_rels/document.xml.rels", relations(&links).as_bytes());
    let body = format!(
        r#"<w:document {NAMES}><w:body><w:p><w:r><w:t>Words.</w:t></w:r></w:p><w:sectPr>{section}<w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    put("word/document.xml", body.as_bytes());
    zip.finish().unwrap();
    page(import(&folder.path("paper.docx")).unwrap())
}

/// The picture of a header, so many millimetres large.
fn picture(behind: u8, width: u32, height: u32) -> String {
    let (width, height) = (width * 36_000, height * 36_000);
    format!(
        r#"<w:r><w:drawing><wp:anchor behindDoc="{behind}"><wp:extent cx="{width}" cy="{height}"/><a:graphic><a:blip r:embed="rId1"/></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

const WORDS: &str = "<w:r><w:t>Harbour office</w:t></w:r>";

#[test]
fn words_letterhead_is_behind_every_page() {
    let whole = picture(1, 210, 297);
    let (set, notes) = word(&[("default", &(whole.clone() + WORDS))]);
    assert!(set.contains(&format!("background: {ALL}")), "{set}");
    assert!(set.contains("header: [Harbour office]"), "{set}");
    assert!(notes.is_empty(), "{notes:?}");

    // As Word wrote a picture that is a watermark.
    let older = r#"<w:r><w:pict><v:shape style="position:absolute;width:595.3pt;height:841.9pt;z-index:-251658752"><v:imagedata r:id="rId1"/></v:shape></w:pict></w:r>"#;
    let (set, notes) = word(&[("default", older)]);
    assert!(set.contains(&format!("background: {ALL}")), "{set}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn words_letterhead_is_behind_the_first_page_alone() {
    let first = picture(1, 210, 297) + WORDS;
    let (set, notes) = word(&[("first", &first), ("default", WORDS)]);
    let alone = format!("background: (context if here().page() == 1 {{ {ALL} }})");
    assert!(set.contains(&alone), "{set}");
    assert!(set.contains("header: [Harbour office]"), "{set}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_logo_or_a_picture_before_the_words_is_no_letterhead() {
    for picture in [picture(1, 40, 20), picture(0, 210, 297)] {
        let (set, notes) = word(&[("default", &(picture + WORDS))]);
        assert!(!set.contains("background"), "{set}");
        assert!(notes.join("\n").contains("a picture"), "{notes:?}");
    }
}

#[test]
fn latex_draws_one_before_each_page() {
    let latex = |setup: &str| {
        let folder = Folder::new();
        folder.write("art/paper.png", PNG);
        let text = format!(
            "\\documentclass{{article}}\n{setup}\n\\begin{{document}}\nWords.\n\\end{{document}}\n"
        );
        folder.write("paper.tex", text.as_bytes());
        page(import(&folder.path("paper.tex")).unwrap())
    };
    let shown = "\\includegraphics[width=\\paperwidth,height=\\paperheight]{art/paper.png}";
    let alone = format!("background: (context if here().page() == 1 {{ {ALL} }})");
    let every = format!("background: {ALL}");
    for (setup, is) in [
        (
            format!("\\AddToHook{{shipout/background}}{{\\put(0,-\\paperheight){{{shown}}}}}"),
            &every,
        ),
        (
            format!("\\AddToShipoutPictureBG{{\\AtPageLowerLeft{{{shown}}}}}"),
            &every,
        ),
        (
            format!("\\AddToShipoutPictureBG*{{\\AtPageLowerLeft{{{shown}}}}}"),
            &alone,
        ),
    ] {
        let (set, notes) = latex(&setup);
        assert!(set.contains(is), "{setup}\n{set}");
        assert!(notes.is_empty(), "{notes:?}");
    }
    let (set, _) = latex(
        "\\AddToHook{shipout/background}{\\put(9,-9){\\includegraphics[width=2cm]{art/paper.png}}}",
    );
    assert!(!set.contains("background"), "{set}");
}
