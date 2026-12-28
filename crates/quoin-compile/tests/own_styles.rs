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
    #let turned(body) = box(rotate(3deg, body))\n\
    #let plain-box(body) = block(width: 100%, inset: 8pt, fill: rgb(\"#eef2f7\"), body)\n";
const TEXT: &str = "#import \"/quoin-styles.typ\": key-finding, term, hung, turned\n\
    #set text(size: 10pt)\n\n\
    Plain words.\n\n#key-finding[Dry for *nine* days.]\n\nSome #term[mooring] words, #turned[odd].\n\n\
    #hung[Smith, J. (1998).]\n";

fn made(format: &ExportFormat, part: Option<&str>) -> String {
    written(TEXT, format, part)
}

fn written(source: &str, format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), source).unwrap();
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

/// A heading, a paragraph and a list in one box (#454).
const BOXED: &str = "#import \"/quoin-styles.typ\": key-finding, plain-box\n\n\
    Before.\n\n#plain-box[\n\n== What you need\n\nBring this.#footnote[Or that.]\n\n- A coat\n\n\
    #figure(table(columns: 1, [a]), caption: [In it])\n\n]\n\n\
    #key-finding[\n\nOne.\n\n- Two\n\n]\n\nAfter.\n";

#[test]
fn a_box_round_several_blocks_is_one_box_in_word() {
    let body = written(BOXED, &ExportFormat::Docx, Some("word/document.xml"));
    let boxes: Vec<&str> = body.split("<w:tbl><w:tblPr><w:tblW w:w=\"").collect();
    assert!(boxes[1].contains("w:fill=\"EEF2F7\""), "{body}");
    let (first, after) = boxes[1].split_once("After.").unwrap_or((boxes[1], ""));
    for one in ["What you need", "Bring this.", "A coat", "In it"] {
        assert!(first.contains(one), "{one}\n{body}");
    }
    assert!(first.contains("<w:pStyle w:val=\"Heading2\"/>"), "{body}");
    assert_eq!(after, "");
    // Its words are as any others, so they have no style of their own.
    assert!(!first.contains("Own-plain-box"), "{body}");
    // Those with letters of their own have a style without the box.
    assert!(boxes[2].contains("<w:tcBorders><w:left w:val=\"single\" w:sz=\"16\" w:space=\"0\" w:color=\"1F5FA8\"/></w:tcBorders><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EEF4FB\"/>"), "{body}");
    assert!(
        boxes[2].contains("<w:pStyle w:val=\"Own-key-finding-within\"/>"),
        "{body}"
    );
    let styles = written(BOXED, &ExportFormat::Docx, Some("word/styles.xml"));
    assert!(styles.contains("w:styleId=\"Own-key-finding-within\"><w:name w:val=\"Key finding (words in a box)\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:jc w:val=\"center\"/></w:pPr>"), "{styles}");
    assert!(!styles.contains("Own-plain-box-within"), "{styles}");
}

#[test]
fn a_box_round_several_blocks_is_one_box_in_latex_and_a_web_page() {
    let tex = written(BOXED, &ExportFormat::Latex, Some("main.tex"));
    for one in [
        "\\usepackage[skins,breakable]{tcolorbox}\n\\definecolor{plain-box-box}{HTML}{EEF2F7}\n\\newtcolorbox{plain-box-box}{",
        "borderline west={2pt}{0pt}{key-finding-box-line}",
        "\\begin{plain-box-box}\n\n\\subsection{What you need}",
        // Nothing floats in a box, and a footnote goes under the page.
        "\\begin{center}\n\n\\noindent\\begin{tabular}",
        "\\captionof{table}{In it}\n\\end{center}\n\\end{plain-box-box}\n\\footnotetext[1]{Or that.}",
        "\\item \\textbf{Two}",
    ] {
        assert!(tex.contains(one), "{one}\n{tex}");
    }
    let page = written(BOXED, &ExportFormat::Html, None);
    let (_, boxed) = page.split_once("<div class=\"key-finding\"").unwrap();
    // No list in a span, which no web page may have.
    for one in [
        "<li><span style=\"font-family",
        "<p><span style=\"font-family",
    ] {
        assert!(boxed.contains(one), "{one}\n{boxed}");
    }
}

#[test]
fn what_is_kept_on_one_page_is_in_every_export() {
    let source = "#import \"/quoin-styles.typ\": plain-box\n\n#outline()\n\n= Quiz\n\n\
        #block(breakable: false)[\n\n== First <first>\n\nWhich?#footnote[Of two.]\n\n\
        #figure(table(columns: 1, [a]), caption: [Tides]) <tides>\n\n\
        #plain-box[\n\nOne.\n\nTwo.\n\n]\n\nLast of it.\n\n]\n\n\
        After, see @tides.\n\n#figure(table(columns: 1, [b]), caption: [Free])\n";
    let fits = quoin_source::TOGETHER_FITS;
    for source in [source.to_string(), format!("{fits}{source}")] {
        let word = written(&source, &ExportFormat::Docx, Some("word/document.xml"));
        let (_, kept) = word.split_once("\"Heading2\"/>").unwrap();
        let (kept, after) = kept.split_once("Last of it.").unwrap();
        // All but the last, from the heading on.
        let paragraphs = kept.matches("<w:p>").count();
        assert_eq!(kept.matches("<w:keepNext/>").count(), paragraphs, "{kept}");
        assert!(
            kept.ends_with("<w:p><w:pPr><w:keepLines/></w:pPr><w:r><w:t xml:space=\"preserve\">"),
            "{kept}"
        );
        assert!(!after.contains("keepLines"), "{after}");

        let latex = written(&source, &ExportFormat::Latex, Some("main.tex"));
        let (_, kept) = latex.split_once("\\begin{onepage}\n").unwrap();
        let (kept, after) = kept
            .split_once("\\end{onepage}\n\\footnotetext[1]{Of two.}")
            .unwrap();
        // Nothing floats in it, and the others still do.
        assert!(kept.contains("\\captionof{table}{Tides}"), "{kept}");
        assert!(kept.contains("\\begin{plain-box-box}"), "{kept}");
        assert!(after.contains("\\begin{table}[htbp]"), "{after}");
        assert_eq!(latex.matches("\\begin{onepage}").count(), 1);
        assert!(latex.contains("\\newenvironment{onepage}"));
        assert!(latex.contains("\\tableofcontents"), "{latex}");

        let page = written(&source, &ExportFormat::Html, None);
        assert!(
            page.contains("<div style=\"break-inside: avoid\">"),
            "{page}"
        );
    }
    let without = written("= One\n\nTwo.\n", &ExportFormat::Latex, Some("main.tex"));
    assert!(!without.contains("onepage"));
}

#[test]
fn a_part_of_the_page_in_columns_is_in_every_export() {
    // #501.
    let source = "= Cake\n\nFor eight.\n\n#columns(2, gutter: 2em)[\n\n- Butter\n- Eggs\n\n\
        #colbreak()\n\n#figure(table(columns: 1, [a]), caption: [Weights])\n\n]\n\nMix.\n";
    let evened = quoin_source::EVEN_COLUMNS;
    for source in [source.to_string(), format!("{evened}{source}")] {
        let word = written(&source, &ExportFormat::Docx, Some("word/document.xml"));
        let (_, word) = word.split_once("For eight.").unwrap();
        // What is above ends its section, and so do the columns.
        let ends = word.matches("<w:type w:val=\"continuous\"/>").count();
        assert_eq!(ends, 2, "{word}");
        let (inside, after) = word.split_once("<w:cols w:num=\"2\"").unwrap();
        assert!(inside.contains("Butter") && inside.contains("<w:br w:type=\"column\"/>"));
        assert!(after.contains("Mix."));

        let latex = written(&source, &ExportFormat::Latex, Some("main.tex"));
        assert!(latex.contains("\\usepackage{multicol}"));
        let (_, inside) = latex.split_once("\\begin{multicols}{2}\n").unwrap();
        let (inside, after) = inside.split_once("\n\\end{multicols}\n").unwrap();
        assert!(inside.contains("\\columnbreak\n"), "{inside}");
        // Nothing floats in there.
        assert!(inside.contains("\\captionof{table}{Weights}"), "{inside}");
        assert!(after.contains("Mix."));

        let page = written(&source, &ExportFormat::Html, None);
        for one in ["columns: 2; column-gap: 2em", "break-before: column"] {
            assert_eq!(page.matches(one).count(), 1, "{one}\n{page}");
        }
    }
    let kept = source.replace("#columns", "#block(breakable: false)[\n\n#columns") + "\n]\n";
    let latex = written(&kept, &ExportFormat::Latex, Some("main.tex"));
    let (_, inside) = latex.split_once("\\begin{onepage}").unwrap();
    let (inside, _) = inside.split_once("\\end{onepage}").unwrap();
    assert!(inside.contains("\\begin{multicols}{2}"), "{inside}");
    let without = written("= One\n\nTwo.\n", &ExportFormat::Latex, Some("main.tex"));
    assert!(!without.contains("multicol"));
}
