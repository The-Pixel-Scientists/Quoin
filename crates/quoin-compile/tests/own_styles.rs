// SPDX-License-Identifier: AGPL-3.0-or-later
//! The styles a document made for itself, in every export that starts from
//! Typst's HTML (#305).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const STYLES: &str = "#let key-finding(body) = block(width: 100%, inset: 8pt, fill: rgb(\"#eef4fb\"), \
    stroke: (left: 2pt + rgb(\"#1f5fa8\")), align(center, text(font: \"Source Sans 3\", size: 13pt, \
    weight: \"bold\", body)))\n\
    #let term(body) = text(style: \"italic\", fill: rgb(\"#a03020\"), underline(body))\n\
    #let caption-style(body) = pad(left: 1cm, block(width: 100%, body))\n\
    #let hung(body) = pad(left: 1cm, block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() }))\n\
    #let turned(body) = box(rotate(3deg, body))\n";
const TEXT: &str = "#import \"/quoin-styles.typ\": key-finding, term, hung, turned\n\
    #set text(size: 10pt)\n\n\
    Plain words.\n\n#key-finding[Dry for *nine* days.]\n\nSome #term[mooring] words, #turned[odd].\n\n\
    #hung[Smith, J. (1998).]\n";

fn made(format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), TEXT).unwrap();
    std::fs::write(folder.path().join("quoin-styles.typ"), STYLES).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    let Some(part) = part else {
        return String::from_utf8(file).unwrap();
    };
    let mut text = String::new();
    zip::ZipArchive::new(Cursor::new(&file[..]))
        .unwrap()
        .by_name(part)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn word_has_a_style_of_its_own_for_each() {
    let body = made(&ExportFormat::Docx, Some("word/document.xml"));
    // By name, and with nothing put on the words besides, so that changing
    // the style in Word changes them.
    assert!(
        body.contains("<w:p><w:pPr><w:pStyle w:val=\"Own-key-finding\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Dry for </w:t></w:r>"),
        "{body}"
    );
    assert!(
        body.contains("<w:r><w:rPr><w:rStyle w:val=\"Own-term\"/></w:rPr><w:t xml:space=\"preserve\">mooring</w:t></w:r>"),
        "{body}"
    );
    assert!(body.contains("odd"), "{body}");
    let styles = made(&ExportFormat::Docx, Some("word/styles.xml"));
    for one in [
        "w:styleId=\"Own-key-finding\"><w:name w:val=\"Key finding\"/><w:basedOn w:val=\"Normal\"/>",
        "<w:left w:val=\"single\" w:sz=\"16\" w:space=\"8\" w:color=\"1F5FA8\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EEF4FB\"/><w:jc w:val=\"center\"/></w:pPr>",
        "<w:b/><w:sz w:val=\"26\"/></w:rPr>",
        "<w:i/><w:color w:val=\"A03020\"/><w:u w:val=\"single\"/></w:rPr>",
        "<w:ind w:left=\"567\"/>",
        "<w:ind w:left=\"1287\" w:hanging=\"720\"/>",
    ] {
        assert!(styles.contains(one), "{one}\n{styles}");
    }
    assert!(!styles.contains("Turned"), "{styles}");
}

#[test]
fn a_web_page_and_latex_look_like_it() {
    let page = made(&ExportFormat::Html, None);
    for one in [
        "<div class=\"key-finding\" style=\"margin: 1em 0 1em 0; padding: 0.7em; background: #eef4fb; border-left: 2pt solid #1f5fa8\">",
        "font-family: 'Source Sans 3'; font-size: 1.30em; font-weight: bold",
        "margin: 1em 0 1em 1cm; padding-left: calc(0em + 1.27cm); text-indent: -1.27cm",
        "<span class=\"term\"><span style=\"color: #a03020\"><span style=\"font-style: italic\">",
    ] {
        assert!(page.contains(one), "{one}\n{page}");
    }
    let tex = made(&ExportFormat::Latex, Some("main.tex"));
    assert!(
        tex.contains("\\textcolor[HTML]{A03020}{\\textit{\\uline{mooring}}}"),
        "{tex}"
    );
    assert!(tex.contains("\\textbf{Dry for "), "{tex}");
    assert!(
        tex.contains(
            "\n\n\\hangindent=1.27cm\\relax\\hangafter=1\\relax\\noindent Smith, J. (1998)."
        ),
        "{tex}"
    );
}
