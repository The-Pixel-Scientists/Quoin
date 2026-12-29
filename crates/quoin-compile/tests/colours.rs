// SPDX-License-Identifier: AGPL-3.0-or-later
//! Highlighted, struck through and coloured words in every export (#281), and
//! larger and smaller ones (#475), and those of another language (#497).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const TEXT: &str = "= Late #text(fill: red)[news]\n\nA #highlight[marked] and #strike[gone] word, #text(fill: rgb(\"#b00020\"))[red, *bold* and #link(\"https://example.org\")[linked]], then #text(fill: luma(90), size: 9pt)[grey].\n\n#let accent = rgb(\"#123456\")\n#show heading.where(level: 2): set text(fill: accent)\n\n== By the template\n\n#text(fill: accent)[Worked out.] #text(fill: red)[Outer #text(fill: accent)[inner].]\n";

/// The file as `format`, or `part` of one that is a zip.
fn made(format: &ExportFormat, part: Option<&str>) -> String {
    from(TEXT, format, part)
}

fn from(text: &str, format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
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
fn a_web_page_shows_them() {
    let html = made(&ExportFormat::Html, None);
    for words in [
        "<mark>marked</mark>",
        "<s>gone</s>",
        "Late <span style=\"color: #ff4136\">news</span>",
        "<span style=\"color: #b00020\">red, </span><strong><span style=\"color: #b00020\">bold</span></strong>",
        "<span style=\"color: #5a5a5a\"><span style=\"font-size: 9pt\">grey</span></span>",
        // One that cannot be read here is not the colour of the words round it.
        "<span style=\"color: #ff4136\">Outer </span>inner<span style=\"color: #ff4136\">.</span>",
    ] {
        assert!(html.contains(words), "{words} in {html}");
    }
    // What a template says of its headings is not the writer's.
    assert!(!html.contains("#123456"), "{html}");
}

#[test]
fn a_word_file_shows_them() {
    let xml = made(&ExportFormat::Docx, Some("word/document.xml"));
    for words in [
        "<w:highlight w:val=\"yellow\"/></w:rPr><w:t xml:space=\"preserve\">marked",
        "<w:strike/></w:rPr><w:t xml:space=\"preserve\">gone",
        "<w:color w:val=\"B00020\"/></w:rPr><w:t xml:space=\"preserve\">red, ",
        "<w:b/><w:color w:val=\"B00020\"/></w:rPr><w:t xml:space=\"preserve\">bold",
        "<w:color w:val=\"5A5A5A\"/><w:sz w:val=\"18\"/></w:rPr><w:t xml:space=\"preserve\">grey",
    ] {
        assert!(xml.contains(words), "{words} in {xml}");
    }
    assert!(!xml.contains("123456"));
}

#[test]
fn slides_show_them() {
    let all: String = (1..=2)
        .map(|n| {
            made(
                &ExportFormat::Pptx,
                Some(&format!("ppt/slides/slide{n}.xml")),
            )
        })
        .collect();
    for words in [
        "<a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight>",
        "<a:solidFill><a:srgbClr val=\"B00020\"/></a:solidFill>",
        "strike=\"sngStrike\"",
    ] {
        assert!(all.contains(words), "{words} in {all}");
    }
}

#[test]
fn latex_shows_them() {
    let tex = made(&ExportFormat::Latex, Some("main.tex"));
    for words in [
        "\\newcommand{\\hl}",
        "\\hl{marked}",
        "\\sout{gone}",
        "\\textcolor[HTML]{B00020}{red, }\\textbf{\\textcolor[HTML]{B00020}{bold}}",
    ] {
        assert!(tex.contains(words), "{words} in {tex}");
    }
}

const SIZES: &str = "= Rain #text(size: 1.5em)[now]\n\nA #text(size: 2em)[large *and bold*, #text(size: 0.8em)[less so]] word.\n\n- #text(fill: red)[#text(size: 0.65em)[Small print]]\n\n#let name = \"Ada\"\n#text(size: 3em)[#name]\n\nAs #text(size: 1em)[ever].\n";

#[test]
fn words_keep_their_size() {
    let html = from(SIZES, &ExportFormat::Html, None);
    for words in [
        "Rain <span style=\"font-size: 1.5em\">now</span>",
        "<span style=\"font-size: 2em\">large </span><strong><span style=\"font-size: 2em\">and bold</span></strong><span style=\"font-size: 2em\">, </span><span style=\"font-size: 1.6em\">less so</span> word",
        "<span style=\"color: #ff4136\"><span style=\"font-size: 0.65em\">Small print</span></span>",
        // What a value says is as large as the place it stands in.
        "<span style=\"font-size: 3em\">Ada</span>",
        "As ever.",
    ] {
        assert!(html.contains(words), "{words} in {html}");
    }
    let xml = from(SIZES, &ExportFormat::Docx, Some("word/document.xml"));
    for words in [
        // A heading's letters are 18 points high, and the text's 11.
        "<w:sz w:val=\"54\"/></w:rPr><w:t xml:space=\"preserve\">now",
        "<w:sz w:val=\"44\"/></w:rPr><w:t xml:space=\"preserve\">large ",
        "<w:b/><w:sz w:val=\"44\"/></w:rPr><w:t xml:space=\"preserve\">and bold",
        "<w:sz w:val=\"14\"/></w:rPr><w:t xml:space=\"preserve\">Small print",
        "<w:sz w:val=\"66\"/></w:rPr><w:t xml:space=\"preserve\">Ada",
    ] {
        assert!(xml.contains(words), "{words} in {xml}");
    }
    let tex = from(SIZES, &ExportFormat::Latex, Some("main.tex"));
    for words in [
        "\\DeclareRobustCommand{\\sized}",
        "Rain \\sized{1.5}{now}",
        "\\textcolor[HTML]{FF4136}{\\sized{0.65}{Small print}}",
        "\\sized{3}{Ada\\par}",
    ] {
        assert!(tex.contains(words), "{words} in {tex}");
    }
    let slide = from(SIZES, &ExportFormat::Pptx, Some("ppt/slides/slide1.xml"));
    for words in ["sz=\"4000\"", "sz=\"3200\"", "sz=\"6000\""] {
        assert!(slide.contains(words), "{words} in {slide}");
    }
}

#[test]
fn headings_have_the_colour_of_the_settings() {
    // #486.
    let text = "#show selector(heading).or(title): set text(fill: rgb(\"#1d5fa8\"))\n\n#title[Menu]\n\n= Starters\n\nSoup.\n";
    let page = from(text, &ExportFormat::Html, None);
    let of = |name: &str| {
        page.lines()
            .any(|l| l.trim_start().starts_with(name) && l.contains("#1d5fa8"))
    };
    assert!(of("h1 {") && of("h2 {"), "{page}");
    let styles = from(text, &ExportFormat::Docx, Some("word/styles.xml"));
    for name in ["Title", "Heading1", "Heading2"] {
        let style = styles.lines().find(|l| l.contains(&format!("\"{name}\"")));
        assert!(style.is_some_and(|l| l.contains("1D5FA8")), "{style:?}");
    }
    // They say it in the style alone, so that a change there changes all.
    let words = from(text, &ExportFormat::Docx, Some("word/document.xml"));
    assert!(!words.contains("1D5FA8"), "{words}");
    let theme = from(text, &ExportFormat::Pptx, Some("ppt/theme/theme1.xml"));
    assert!(theme.contains("1D5FA8"), "{theme}");
}

#[test]
fn lists_have_the_sign_of_the_settings() {
    // #493.
    let text = "#set list(marker: [▪])\n\n- One\n  - Two\n";
    let page = from(text, &ExportFormat::Html, None);
    assert!(page.contains("ul { list-style-type: \"▪  \"; }"), "{page}");
    let numbering = from(text, &ExportFormat::Docx, Some("word/numbering.xml"));
    let signs = |s: &str| {
        numbering
            .matches(&format!("w:lvlText w:val=\"{s}\""))
            .count()
    };
    assert_eq!((signs("▪"), signs("•")), (9, 0), "{numbering}");
    let slides = from(
        text,
        &ExportFormat::Pptx,
        Some("ppt/slideMasters/slideMaster1.xml"),
    );
    assert_eq!(
        slides.matches("<a:buChar char=\"▪\"/>").count(),
        9,
        "{slides}"
    );
    let usual = from("- One\n", &ExportFormat::Html, None);
    assert!(!usual.contains("list-style-type:"), "{usual}");
}

#[test]
fn words_of_another_language_say_so_in_every_export() {
    let text = "#set text(lang: \"en\", region: \"GB\")\n\nThe #text(lang: \"cy\")[hiraeth _am_ adref] of it, a #text(lang: \"fr\")[#text(fill: rgb(\"#b00020\"))[plat du #text(size: 1.5em)[jour]]] and #text(lang: \"la\")[Parus major].\n";
    let html = from(text, &ExportFormat::Html, None);
    for words in [
        "The <span lang=\"cy\">hiraeth </span><em><span lang=\"cy\">am</span></em><span lang=\"cy\"> adref</span> of it",
        "<span lang=\"fr\"><span style=\"color: #b00020\">plat du </span></span>",
        "<span lang=\"fr\"><span style=\"color: #b00020\"><span style=\"font-size: 1.5em\">jour</span></span></span>",
    ] {
        assert!(html.contains(words), "{words} in {html}");
    }
    let word = from(text, &ExportFormat::Docx, Some("word/document.xml"));
    for words in [
        "<w:rPr><w:i/><w:lang w:val=\"cy-GB\"/></w:rPr><w:t xml:space=\"preserve\">am<",
        "<w:color w:val=\"B00020\"/><w:lang w:val=\"fr-FR\"/></w:rPr><w:t xml:space=\"preserve\">plat du ",
        "<w:lang w:val=\"la-Latn\"/></w:rPr><w:t xml:space=\"preserve\">Parus major",
        "<w:r><w:t xml:space=\"preserve\"> of it, a ",
    ] {
        assert!(word.contains(words), "{words} in {word}");
    }
    let tex = from(text, &ExportFormat::Latex, Some("main.tex"));
    for words in [
        "\\usepackage[english]{babel}\n\\babelprovide[import=cy]{welsh}\n\\babelprovide[import=fr]{french}\n\\babelprovide[import=la]{latin}\n",
        // With the space after the word in italics.
        "The \\foreignlanguage{welsh}{hiraeth }\\emph{\\foreignlanguage{welsh}{am}} \\foreignlanguage{welsh}{adref} of",
        "\\foreignlanguage{latin}{Parus major}.",
    ] {
        assert!(tex.contains(words), "{words} in {tex}");
    }
    let slides = from(text, &ExportFormat::Pptx, Some("ppt/slides/slide1.xml"));
    let latin = "<a:rPr lang=\"la-Latn\"";
    assert!(slides.contains(latin), "{slides}");
}

/// Issue #549.
#[test]
fn paragraphs_in_a_cell_have_space_between_them() {
    let text = "#table(\n  columns: (1fr, 2fr),\n  [One], [\n    Two\n\n    - Three\n    - Four\n\n    Five\n  ],\n)\n\n#align(center)[*#text(size: 2em)[Six]*]\n\nSeven.\n";
    let html = from(text, &ExportFormat::Docx, Some("word/document.xml"));
    let cell = html.split_once(">Two<").unwrap();
    let above = cell.0.rsplit_once("<w:p>").unwrap().1;
    assert!(above.contains("<w:spacing w:after=\"120\"/>"), "{above}");
    let (three, four) = cell.1.split_once(">Four<").unwrap();
    assert!(!three.contains("w:after=\"120\"/><w:contextual"), "{three}");
    let last = three.rsplit_once("<w:p>").unwrap().1;
    assert!(last.contains("<w:spacing w:after=\"120\"/>"), "{last}");
    assert!(!four.contains("w:after=\"120\""), "{four}");
    let tex = from(text, &ExportFormat::Latex, Some("main.tex"));
    for words in [
        "One & Two\\par\\setlength{\\parskip}{0.5\\baselineskip} ",
        "\\begin{center}\n\\sized{2}{\\textbf{Six}\\par}\n\\end{center}",
    ] {
        assert!(tex.contains(words), "{words} in {tex}");
    }
}

/// Issue #549.
#[test]
fn words_on_a_dark_cell_are_white_everywhere() {
    let cells = "#table(\n  columns: 2,\n  table.cell(fill: rgb(\"#1f3864\"))[\n    One #text(fill: rgb(\"#ffdc00\"))[two]\n\n    - Three\n  ],\n  table.cell(fill: rgb(\"#dbe9fb\"))[Four],\n)\n";
    let text = &format!("{}{cells}", quoin_source::LIGHT_WORDS);
    let html = from(text, &ExportFormat::Html, None);
    assert!(
        html.contains("background: #1f3864; color: #ffffff"),
        "{html}"
    );
    assert!(
        html.contains("background: #dbe9fb; color: #1f2328"),
        "{html}"
    );
    let word = from(text, &ExportFormat::Docx, Some("word/document.xml"));
    for words in [
        "<w:rPr><w:color w:val=\"FFFFFF\"/></w:rPr><w:t xml:space=\"preserve\">One ",
        "<w:color w:val=\"FFDC00\"/></w:rPr><w:t xml:space=\"preserve\">two",
        // The sign of the item.
        "<w:rPr><w:color w:val=\"FFFFFF\"/></w:rPr></w:pPr><w:r>",
        "<w:r><w:t xml:space=\"preserve\">Four",
    ] {
        assert!(word.contains(words), "{words} in {word}");
    }
    let tex = from(text, &ExportFormat::Latex, Some("main.tex"));
    let start = "\\cellcolor[HTML]{1F3864}\\leavevmode\\color[HTML]{FFFFFF}One";
    assert!(tex.contains(start), "{tex}");
    // Nothing says so in a document of before.
    let before = from(cells, &ExportFormat::Html, None);
    assert!(!before.contains("color: #ffffff"), "{before}");
}

/// Issue #564.
#[test]
fn the_shading_of_a_table_is_in_its_colour_everywhere() {
    let blue = Some([0x1f, 0x38, 0x64]);
    let fill = quoin_source::Shades::Both.typst(blue).unwrap();
    let text = &format!(
        "{}#table(\n  columns: 2,\n  fill: {fill},\n  table.header[One][Two],\n  [Three], [Four],\n  [Five], [Six],\n)\n",
        quoin_source::LIGHT_WORDS
    );
    let html = from(text, &ExportFormat::Html, None);
    assert!(
        html.contains("background: #1f3864; color: #ffffff"),
        "{html}"
    );
    assert!(html.contains("background: #d2d7e0"), "{html}");
    let word = from(text, &ExportFormat::Docx, Some("word/document.xml"));
    assert_eq!(word.matches("w:fill=\"1F3864\"").count(), 2, "{word}");
    assert_eq!(word.matches("w:fill=\"D2D7E0\"").count(), 2, "{word}");
    let tex = from(text, &ExportFormat::Latex, Some("main.tex"));
    for colour in ["1F3864", "D2D7E0"] {
        assert!(tex.contains(colour), "{colour} in {tex}");
    }
}
