// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Word or LaTeX file looks like the template it was made with (issue #356).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;

use quoin_compile::{Compiler, ExportFormat, Location};

mod common;

type Files = HashMap<String, Vec<u8>>;

fn export(folder: &Path, format: &ExportFormat) -> Files {
    let mut compiler = Compiler::open(&Location::find(folder).unwrap()).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = Files::new();
    for n in 0..zip.len() {
        let mut part = zip.by_index(n).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        out.insert(part.name().unwrap().into_owned(), bytes);
    }
    out
}

fn text(files: &Files, name: &str) -> String {
    String::from_utf8(files[name].clone()).unwrap()
}

/// The template called `name` with its example, exported.
fn template(name: &str, format: &ExportFormat) -> Files {
    let root = tempfile::tempdir().unwrap();
    let all = common::templates(root.path());
    let (_, folder, _) = all.iter().find(|(n, ..)| n == name).unwrap();
    export(folder, format)
}

/// The line of Word's styles for `style`.
fn style(files: &Files, style: &str) -> String {
    let styles = text(files, "word/styles.xml");
    let named = format!("w:styleId=\"{style}\"");
    let line = styles.lines().find(|l| l.contains(&named));
    line.unwrap_or_else(|| panic!("no {style}")).to_owned()
}

#[test]
fn word_has_the_templates_letters_and_colours() {
    let files = template("newsletter", &ExportFormat::Docx);
    let title = style(&files, "Title");
    for part in [
        "w:ascii=\"Source Sans 3\"",
        "<w:b/>",
        "<w:color w:val=\"14532D\"/>",
        // 3.6 times the words, which are 10.5 points high.
        "<w:sz w:val=\"76\"/>",
    ] {
        assert!(title.contains(part), "{part} in {title}");
    }
    let styles = text(&files, "word/styles.xml");
    let words = styles.lines().find(|l| l.contains("docDefaults")).unwrap();
    assert!(words.contains("Source Serif 4"), "{words}");
    assert!(words.contains("<w:sz w:val=\"21\"/>"), "{words}");
    assert!(style(&files, "Hyperlink").contains("9A3F0A"));
}

#[test]
fn what_stands_above_the_columns_still_does() {
    let document = text(
        &template("article", &ExportFormat::Docx),
        "word/document.xml",
    );
    let sections: Vec<&str> = document.split("<w:sectPr>").collect();
    assert_eq!(sections.len(), 3, "{document}");
    let [front, writing, end] = sections[..] else {
        unreachable!();
    };
    assert!(front.contains("Abstract") && !front.contains("Introduction"));
    // The settings of a section come after what is in it.
    assert!(!writing.contains("<w:cols w:num"));
    assert!(writing.contains("Introduction"));
    assert!(end.contains("w:left=\"1020\""), "{end}");
    assert!(end.contains("<w:type w:val=\"continuous\"/>"), "{end}");
}

#[test]
fn white_words_on_a_dark_ground_are_not_white_on_paper() {
    let files = template("briefing", &ExportFormat::Docx);
    let title = style(&files, "Title");
    assert!(title.contains("<w:color w:val=\"0B3C49\"/>"), "{title}");
}

#[test]
fn a_poster_comes_out_to_scale() {
    let files = template("poster", &ExportFormat::Docx);
    let document = text(&files, "word/document.xml");
    assert!(document.contains("<w:pgSz w:w=\"11906\" w:h=\"16838\"/>"));
    let styles = text(&files, "word/styles.xml");
    let words = styles.lines().find(|l| l.contains("docDefaults")).unwrap();
    // 30 points on A1 is 10.6 on A4.
    assert!(words.contains("<w:sz w:val=\"21\"/>"), "{words}");
}

#[test]
fn the_fonts_go_along() {
    let files = template("report", &ExportFormat::Docx);
    let table = text(&files, "word/fontTable.xml");
    let rels = text(&files, "word/_rels/fontTable.xml.rels");
    let fonts: Vec<_> = files.keys().filter(|n| n.ends_with(".odttf")).collect();
    assert_eq!(fonts.len(), 6, "{fonts:?}");
    for name in fonts {
        let name = name.strip_prefix("word/").unwrap();
        assert!(rels.contains(&format!("Target=\"{name}\"")), "{rels}");
    }
    assert_eq!(table.matches("<w:embed").count(), 6, "{table}");
    assert!(text(&files, "word/settings.xml").contains("<w:embedTrueTypeFonts/>"));
}

#[test]
fn a_plain_document_is_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), "= One\n\nWords.\n").unwrap();
    let files = export(folder.path(), &ExportFormat::Docx);
    assert!(!files.contains_key("word/fontTable.xml"));
    assert!(style(&files, "Heading1").contains("<w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr>"));
}

#[test]
fn a_template_of_someone_elses_has_its_letters_too() {
    let folder = tempfile::tempdir().unwrap();
    let main = "#let paper(body) = {\n  set text(size: 9pt)\n  show heading: set text(fill: rgb(\"#aa0000\"), weight: \"regular\", size: 20pt)\n  body\n}\n#show: paper\n\n= One\n\nWords.\n";
    std::fs::write(folder.path().join("main.typ"), main).unwrap();
    let heading = style(&export(folder.path(), &ExportFormat::Docx), "Heading1");
    assert!(
        heading.contains("<w:color w:val=\"AA0000\"/><w:sz w:val=\"40\"/>"),
        "{heading}"
    );
    assert!(!heading.contains("<w:b/>"), "{heading}");
}

#[test]
fn latex_has_the_authors_and_the_abstract_in_their_places() {
    let tex = text(&template("article", &ExportFormat::Latex), "main.tex");
    assert!(
        tex.contains("\\documentclass[10pt,twocolumn]{article}"),
        "{tex}"
    );
    assert!(tex.contains("left=18mm,columnsep=6mm]{geometry}"), "{tex}");
    assert!(
        tex.contains("\\author{Robin Ashdown and Sam Okafor, University of Eastmouth}"),
        "{tex}"
    );
    assert!(tex.contains("\\begin{abstract}\nWe offered"), "{tex}");
    assert!(
        tex.contains("second.\n\\end{abstract}\n\n\\textbf{Keywords:}"),
        "{tex}"
    );
    assert!(!tex.contains("{Abstract}"), "{tex}");
}

#[test]
fn latex_has_a_subtitle_and_a_date() {
    let tex = text(&template("report", &ExportFormat::Latex), "main.tex");
    assert!(tex.contains("wall \\\\ \\large What five"), "{tex}");
    assert!(tex.contains("\\definecolor{headings}{HTML}"), "{tex}");
    let tex = text(&template("thesis", &ExportFormat::Latex), "main.tex");
    assert!(tex.contains("\\date{September 2026}"), "{tex}");
    assert!(tex.contains("\\author{Robin Ashdown}"), "{tex}");
}

#[test]
fn a_picture_is_as_wide_as_the_template_has_it() {
    let document = text(
        &template("newsletter", &ExportFormat::Docx),
        "word/document.xml",
    );
    // From margin to margin, which is 174 millimetres.
    assert!(document.contains("<wp:extent cx=\"6264"), "{document}");
    // Not in the paragraph before it.
    let picture = document.find("<w:drawing>").unwrap();
    let paragraph = document[..picture].rfind("<w:p>").unwrap();
    assert!(!document[paragraph..picture].contains("<w:t"), "{document}");
}

#[test]
fn no_word_is_broken_in_a_narrow_column() {
    let document = text(
        &template("poster", &ExportFormat::Docx),
        "word/document.xml",
    );
    let widths: Vec<usize> = document
        .split("<w:gridCol w:w=\"")
        .skip(1)
        .map(|s| s.split_once('"').unwrap().0.parse().unwrap())
        .collect();
    // Five letters, and the space on either side, at 10.6 points.
    assert!(widths[2] >= 700, "{widths:?}");
    assert!(widths[0] > widths[2], "{widths:?}");
}

#[test]
fn what_only_the_preview_says_has_no_part_in_the_look() {
    let root = tempfile::tempdir().unwrap();
    let all = common::templates(root.path());
    let (_, folder, _) = all.iter().find(|(n, ..)| n == "letter").unwrap();
    // Nothing is written yet but a word, under a long prompt in grey.
    let start = "#import \"template/lib.typ\": *\n#show: letter\n\n#slot(\"sender\")\n\n#slot(\"body\")\n\n";
    let prompt = "#prompt[Say why you are writing, in as many words as that takes.]\n\n";
    std::fs::write(folder.join("main.typ"), format!("{start}{prompt}Yes.\n")).unwrap();
    let files = export(folder, &ExportFormat::Docx);
    let styles = text(&files, "word/styles.xml");
    let words = styles.lines().find(|l| l.starts_with("<w:docDefaults>"));
    let words = words.unwrap();
    assert!(words.contains("w:ascii=\"Source Serif 4\""), "{words}");
    assert!(!words.contains("<w:color"), "{words}");
    let body = text(&files, "word/document.xml");
    assert!(body.contains("Yes.") && !body.contains("Say why"), "{body}");
}

#[test]
fn a_letter_in_latex_has_its_subject_under_who_it_is_to() {
    let root = tempfile::tempdir().unwrap();
    let all = common::templates(root.path());
    let (_, folder, _) = all.iter().find(|(n, ..)| n == "letter").unwrap();
    let source = "#import \"template/lib.typ\": *\n#show: letter\n\n#slot(\"recipient\")\n\nHarbour Board\n\n#slot(\"date\")\n\n1 April\n\n#slot(\"subject\")\n\nThe wall\n\n#slot(\"body\")\n\nDear Pat,\n";
    std::fs::write(folder.join("main.typ"), source).unwrap();
    let files = export(folder, &ExportFormat::Latex);
    let tex = files.keys().find(|n| n.ends_with(".tex")).unwrap();
    let tex = text(&files, tex);
    // LaTeX's own title would start another page, without the date.
    let body = "Harbour Board\n\n1 April\n\n\\section*{The wall}\n\nDear Pat,";
    assert!(tex.contains(body), "{tex}");
    assert!(!tex.contains("\\maketitle"), "{tex}");
}

#[test]
fn an_abstract_of_a_heading_alone_ends_too() {
    let root = tempfile::tempdir().unwrap();
    let all = common::templates(root.path());
    let (_, folder, _) = all.iter().find(|(n, ..)| n == "article").unwrap();
    let source = "#import \"template/lib.typ\": *\n#show: article\n\n#slot(\"title\")\n\nTides\n\n#slot(\"abstract\")\n\n== In short\n\n#slot(\"body\")\n\n= Start\n\nWords.\n";
    std::fs::write(folder.join("main.typ"), source).unwrap();
    let files = export(folder, &ExportFormat::Latex);
    let tex = files.keys().find(|n| n.ends_with(".tex")).unwrap();
    let tex = text(&files, tex);
    let count = |what: &str| tex.matches(what).count();
    assert_eq!(
        (count("\\begin{abstract}"), count("\\end{abstract}")),
        (1, 1),
        "{tex}"
    );
}
