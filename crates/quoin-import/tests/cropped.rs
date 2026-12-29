// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures that a document crops, turns or puts in a circle come in as they
//! look there, with the whole one beside them (issue #567).

mod common;

use std::io::Write;

use common::{Folder, check};
use quoin_import::{Imported, import};
use zip::write::SimpleFileOptions;

const WORD: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const OPEN: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;

/// 600 dots by 300, with nothing said of how close they are.
const QUAY: &[u8] = include_bytes!("latex/figures/quay.png");

/// The name of the first picture and how wide it is, and all files that came
/// with how large each is in dots.
fn shown(name: &str, files: &[(&str, &[u8])]) -> (String, Vec<String>) {
    let folder = Folder::new();
    if name.ends_with(".tex") {
        for (name, bytes) in files {
            folder.write(name, bytes);
        }
    } else {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(folder.path(name)).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    let imported: Imported = import(&folder.path(name)).unwrap();
    check(&imported);
    let (_, picture) = imported.main.split_once("image(\"assets/").unwrap();
    let picture = picture.split(')').next().unwrap().replace('"', "");
    let dots = |(path, bytes): &(String, Vec<u8>)| {
        let side = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let name = path.trim_start_matches("assets/");
        format!("{name} {}x{}", side(16), side(20))
    };
    let files = imported.files.iter();
    let kept = files.filter(|(p, _)| p.starts_with("assets/")).map(dots);
    (picture, kept.collect())
}

/// A picture in Word, so many centimetres wide and high before it is turned.
fn word((wide, high): (u32, u32), cut: &str, turned: &str, form: &str) -> (String, Vec<String>) {
    let relations = |target: &str, kind: &str| {
        format!(
            r#"<Relationships><Relationship Id="a" Type="x/{kind}" Target="{target}"/></Relationships>"#
        )
    };
    let (wide, high) = (wide * 360_000, high * 360_000);
    let body = format!(
        r#"<w:document {WORD}><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx="{wide}" cy="{high}"/><a:graphic><pic:pic><pic:blipFill><a:blip r:embed="a"/>{cut}</pic:blipFill><pic:spPr><a:xfrm{turned}><a:ext cx="{wide}" cy="{high}"/></a:xfrm><a:prstGeom prst="{form}"/></pic:spPr></pic:pic></a:graphic></wp:inline></w:drawing></w:r></w:p></w:body></w:document>"#
    );
    let main = relations("word/document.xml", "officeDocument");
    let own = relations("media/quay.png", "image");
    let files: [(&str, &[u8]); 4] = [
        ("_rels/.rels", main.as_bytes()),
        ("word/_rels/document.xml.rels", own.as_bytes()),
        ("word/document.xml", body.as_bytes()),
        ("word/media/quay.png", QUAY),
    ];
    shown("a.docx", &files)
}

/// A drawing in LibreOffice, whose style says `look`.
fn open(look: &str, drawing: &str) -> (String, Vec<String>) {
    let content = format!(
        r#"<office:document-content {OPEN}><office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties {look}/></style:style></office:automatic-styles><office:body><office:text><text:p>{drawing}</text:p></office:text></office:body></office:document-content>"#
    );
    let styles = format!(
        r#"<office:document-styles {OPEN}><office:styles><draw:fill-image draw:name="Quay" xlink:href="Pictures/quay.png"/></office:styles></office:document-styles>"#
    );
    let files: [(&str, &[u8]); 4] = [
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", content.as_bytes()),
        ("styles.xml", styles.as_bytes()),
        ("Pictures/quay.png", QUAY),
    ];
    shown("a.odt", &files)
}

fn latex(options: &str) -> (String, Vec<String>) {
    let text = format!(
        "\\documentclass{{article}}\n\\begin{{document}}\n\\includegraphics[{options}]{{quay}}\n\\end{{document}}\n"
    );
    shown("a.tex", &[("a.tex", text.as_bytes()), ("quay.png", QUAY)])
}

fn is(found: (String, Vec<String>), picture: &str, files: &[&str]) {
    assert_eq!(found.0, picture);
    assert_eq!(found.1, files);
}

#[test]
fn word_crops_and_turns_and_has_circles() {
    let whole = "quay.png 600x300";
    let is_whole = |found| is(found, "quay.png, width: 4cm", &[whole]);
    is_whole(word((4, 2), "", "", "rect"));
    // Room added round it, next to nothing cut away, and all of it.
    is_whole(word(
        (4, 2),
        r#"<a:srcRect l="-9000" r="200"/>"#,
        "",
        "rect",
    ));
    is_whole(word(
        (4, 2),
        r#"<a:srcRect l="60000" r="40000"/>"#,
        "",
        "rect",
    ));
    // A slant is not kept.
    is_whole(word((4, 2), "", r#" rot="600000""#, "rect"));

    let left = r#"<a:srcRect r="50000"/>"#;
    is(
        word((2, 2), left, "", "rect"),
        "quay-cropped.png, width: 2cm",
        &[whole, "quay-cropped.png 300x300"],
    );
    is(
        word((4, 2), "", r#" rot="5400000""#, "rect"),
        "quay-turned-right.png, width: 2cm",
        &[whole, "quay-turned-right.png 300x600"],
    );
    is(
        word(
            (4, 1),
            r#"<a:srcRect b="50000"/>"#,
            r#" rot="16200000""#,
            "rect",
        ),
        "quay-cropped-turned-left.png, width: 1cm",
        &[
            whole,
            "quay-cropped.png 600x150",
            "quay-cropped-turned-left.png 150x600",
        ],
    );
    is(
        word((2, 2), left, "", "ellipse"),
        "quay-cropped-round.png, width: 2cm",
        &[whole, "quay-cropped-round.png 300x300"],
    );
}

#[test]
fn libreoffice_says_it_in_lengths_and_turns() {
    let whole = "quay.png 600x300";
    let frame = |more: &str| {
        format!(
            r#"<draw:frame draw:style-name="g" text:anchor-type="as-char" svg:width="4cm" svg:height="2cm" {more}><draw:image xlink:href="Pictures/quay.png"/></draw:frame>"#
        )
    };
    let none = r#"fo:clip="rect(0cm, 0cm, -1cm, 0cm)""#;
    is(open(none, &frame("")), "quay.png, width: 4cm", &[whole]);
    // 96 dots to the inch: 600 are 6.25 inches.
    is(
        open(r#"fo:clip="rect(0in, 3.125in, 0in, 0in)""#, &frame("")),
        "quay-cropped.png, width: 4cm",
        &[whole, "quay-cropped.png 300x300"],
    );
    is(
        open(
            "",
            &frame(r#"draw:transform="rotate (1.5707963) translate (0cm 4cm)""#),
        ),
        "quay-turned-left.png, width: 2cm",
        &[whole, "quay-turned-left.png 300x600"],
    );
    let circle = r#"<draw:custom-shape draw:style-name="g" text:anchor-type="as-char" svg:width="2cm" svg:height="2cm"><svg:desc>The quay</svg:desc><text:p/><draw:enhanced-geometry draw:type="ooxml-ellipse"/></draw:custom-shape>"#;
    is(
        open(
            r#"draw:fill="bitmap" draw:fill-image-name="Quay" fo:clip="rect(0in, 3in, 0in, 0in)""#,
            circle,
        ),
        "quay-cropped-round.png, alt: The quay, width: 2cm",
        &[whole, "quay-cropped-round.png 600x300"],
    );
}

#[test]
fn latex_trims_in_points_and_turns_to_the_left() {
    let whole = "quay.png 600x300";
    // 72 dots to the inch, from the left, the foot, the right and the top.
    is(
        latex("trim=0 100 300 50bp, clip, width=4cm"),
        "quay-cropped.png, width: 4cm",
        &[whole, "quay-cropped.png 300x150"],
    );
    is(
        latex("trim=0 100 300 50, width=4cm"),
        "quay.png, width: 4cm",
        &[whole],
    );
    let turned = [whole, "quay-turned-right.png 300x600"];
    is(
        latex("width=4cm, angle=-90"),
        "quay-turned-right.png, width: 2cm",
        &turned,
    );
    is(
        latex("angle=270, width=4cm"),
        "quay-turned-right.png, width: 4cm",
        &turned,
    );
}
