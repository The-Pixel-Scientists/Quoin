// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbered equations keep their numbers in the exports that start from
//! HTML, so that "Equation 1" points to something that says so.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const TEXT: &str = "#set math.equation(numbering: \"(1)\")\n\nSee @energy.\n\n$ E = m c^2 $ <energy>\n\nThe words go on\n$ x $\nround $y$ this one.\n\n#math.equation(block: true, numbering: none, $z$)\n";

/// The file as `format`, or `part` of one that is a zip.
fn made(format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), TEXT).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    let Some(part) = part else {
        return String::from_utf8(file).unwrap();
    };
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut text = String::new();
    zip.by_name(part)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn a_web_page_shows_them_at_the_side() {
    let html = made(&ExportFormat::Html, None);
    assert!(html.contains("<div id=\"energy\" style="), "{html}");
    assert_eq!(html.matches("<span>(1)</span>").count(), 1, "{html}");
    assert_eq!(html.matches("<span>(2)</span>").count(), 1, "{html}");
    assert!(
        !html.contains("(3)") && !html.contains("data-number"),
        "{html}"
    );
}

#[test]
fn word_and_powerpoint_keep_them_their_own_way() {
    for (format, part) in [
        (ExportFormat::Docx, "word/document.xml"),
        (ExportFormat::Pptx, "ppt/slides/slide1.xml"),
    ] {
        let xml = made(&format, Some(part));
        assert_eq!(xml.matches("<m:maxDist m:val=\"1\"/>").count(), 2, "{xml}");
        assert_eq!(xml.matches(">#</m:t>").count(), 2, "{xml}");
        assert!(
            xml.contains(">(1)</m:t></m:r></m:e></m:eqArr></m:oMath>"),
            "{xml}"
        );
        assert!(
            xml.contains(">(2)</m:t></m:r></m:e></m:eqArr></m:oMath>"),
            "{xml}"
        );
        // Keynote and the like show the text instead.
        let as_text = xml.matches(" (1)</a:t>").count();
        assert_eq!(as_text, usize::from(part.contains("slide")), "{xml}");
    }
}

#[test]
fn latex_counts_them() {
    let tex = made(&ExportFormat::Latex, Some("main.tex"));
    assert!(
        tex.contains("\\begin{equation}\\label{energy}\nE = m c^2\n\\end{equation}"),
        "{tex}"
    );
    assert!(
        tex.contains("\\begin{equation}\nx\n\\end{equation}"),
        "{tex}"
    );
    assert!(tex.contains("\\[ z \\]"), "{tex}");
}
