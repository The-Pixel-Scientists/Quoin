// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture behind the pages, such as a letterhead, in the exports
//! (issue #471).

use std::collections::HashMap;
use std::io::{Cursor, Read};

use image::{DynamicImage, ImageFormat};
use quoin_compile::{Compiler, ExportFormat, Location, PdfKind};
use quoin_source::{Behind, Config, Document, Frame, Running};

/// Twice as wide as it is high.
fn paper() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let picture = DynamicImage::new_rgb8(40, 20);
    picture.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

/// `text` with that picture and what else `change` asks for, exported.
fn export(text: &str, change: impl Fn(&mut Running), format: &ExportFormat) -> Vec<u8> {
    let mut document = Document::open(text, Config::default());
    let mut running = document.running();
    running.behind = Some(Behind {
        path: "paper.png".into(),
        first: false,
    });
    change(&mut running);
    let patch = document.set_running(&running).unwrap();
    document.apply_locked(&patch).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.typ"), document.source()).unwrap();
    std::fs::write(dir.path().join("paper.png"), paper()).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    compiler.export(format).unwrap().remove(0)
}

/// The files in a zip, as text where they are.
fn parts(file: Vec<u8>) -> HashMap<String, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let count = zip.len();
    let read = |n: usize| {
        let mut part = zip.by_index(n).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        (part.name().unwrap().to_string(), text)
    };
    (0..count).map(read).collect()
}

fn word(text: &str, change: impl Fn(&mut Running)) -> HashMap<String, String> {
    parts(export(text, change, &ExportFormat::Docx))
}

const TEXT: &str = "#set page(paper: \"a4\")\n\nDear Pat,\n\n#pagebreak()\n\nYours, Sam\n";

#[test]
fn word_has_it_in_the_header_as_large_as_the_page() {
    let all = word(TEXT, |r| r.header = "Harbour office".into());
    let header = &all["word/header1.xml"];
    assert!(header.contains("Harbour office"), "{header}");
    assert!(header.contains("behindDoc=\"1\""), "{header}");
    // A4 in Word's units, and the middle third or so of the picture.
    assert!(header.contains("<wp:extent cx=\"7560"), "{header}");
    let cut = header.split("<a:srcRect l=\"").nth(1).unwrap();
    let left: f64 = cut.split('"').next().unwrap().parse().unwrap();
    assert!((left / 1000.0 - 32.3).abs() < 0.2, "{left}");
    assert!(all["word/_rels/header1.xml.rels"].contains("media/behind.png"));
    assert!(all.contains_key("word/media/behind.png"));
    assert!(all["[Content_Types].xml"].contains("Extension=\"png\""));
    assert!(!all["word/document.xml"].contains("w:titlePg"));

    // With no words along the pages it has a header all the same.
    let all = word(TEXT, |r| r.frame = Some(Frame::Thick));
    assert!(all["word/document.xml"].contains("r:id=\"rheader\""));
    assert!(all["word/document.xml"].contains("<w:pgBorders "));
    assert!(all["word/header1.xml"].contains("behindDoc"));
}

#[test]
fn only_on_the_first_page_that_keeps_its_words_and_number() {
    let first = |r: &mut Running| {
        r.behind.as_mut().unwrap().first = true;
        r.header = "Harbour office".into();
        r.footer = "Eastmouth".into();
    };
    let all = word(TEXT, first);
    assert!(!all["word/header1.xml"].contains("behindDoc"));
    let header = &all["word/header3.xml"];
    assert!(header.contains("behindDoc") && header.contains("Harbour office"));
    assert!(all["word/footer3.xml"].contains("Eastmouth"));
    let document = &all["word/document.xml"];
    assert!(document.contains("w:type=\"first\" r:id=\"rheader3\""));
    assert!(document.contains("w:type=\"first\" r:id=\"rfooter3\""));
    assert_eq!(document.matches("<w:titlePg/>").count(), 1);

    // A first page that goes without the words has the picture alone.
    let all = word(TEXT, |r| {
        first(r);
        r.bare_first = true;
    });
    let header = &all["word/header3.xml"];
    assert!(header.contains("behindDoc") && !header.contains("Harbour office"));
    assert!(!all.contains_key("word/footer3.xml"));
}

#[test]
fn a_page_on_its_side_has_it_that_way_round() {
    let text = format!("{TEXT}\n#set page(flipped: true)\n\nA wide page.\n");
    let all = word(&text, |_| {});
    let sizes = ["word/header1.xml", "word/header2.xml"].map(|name| {
        let header = &all[name];
        let extent = header.split("<wp:extent cx=\"").nth(1).unwrap();
        extent[..4].to_string()
    });
    assert_eq!(sizes, ["7560", "1069"]);
}

#[test]
fn latex_draws_it_under_the_line() {
    let latex = |first: bool| {
        let change = |r: &mut Running| {
            r.behind.as_mut().unwrap().first = first;
            r.frame = Some(Frame::Thin);
        };
        parts(export(TEXT, change, &ExportFormat::Latex))
    };
    let all = latex(false);
    let tex = &all["main.tex"];
    let picture = "\\includegraphics[height=\\paperheight]{pictures/behind.png}";
    assert!(tex.find(picture).unwrap() < tex.find("\\fboxrule").unwrap());
    assert!(all.contains_key("pictures/behind.png"));
    assert!(!tex.contains("\\ifletterhead"));
    assert!(latex(true)["main.tex"].contains("\\global\\letterheadfalse"));
}

#[test]
fn an_accessible_pdf_takes_it_without_a_description() {
    let text = format!("#set document(title: \"A letter\")\n{TEXT}");
    let format = ExportFormat::Pdf {
        standard: Some(PdfKind::Ua1),
    };
    let pdf = export(&text, |_| {}, &format);
    assert!(pdf.starts_with(b"%PDF-"));
}

/// One that is written otherwise is read off the pages.
#[test]
fn a_picture_placed_by_hand_is_in_word_too() {
    let text = "#set page(background: place(bottom + right, image(\"paper.png\", width: 3cm)))\n\nDear Pat,\n";
    let all = word(text, |_| {});
    let header = &all["word/header-default.xml"];
    assert!(header.contains("behindDoc"), "{header}");
}
