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
fn a_line_before_the_writing_has_the_templates_letters() {
    let files = template("poster", &ExportFormat::Docx);
    // What the poster says, in white on a dark panel, has a style of its own.
    let message = style(&files, "Own-template-message");
    assert!(message.contains("<w:b/>") && message.contains("<w:sz w:val=\"36\"/>"));
    let document = text(&files, "word/document.xml");
    let line = document
        .split("<w:p>")
        .find(|p| p.contains("Harbours that"));
    let line = line.unwrap();
    assert!(line.contains("w:val=\"Own-template-message\"") && line.contains("FFFFFF"));
    // One that Word has a style for already has only that.
    assert!(!text(&files, "word/styles.xml").contains("Own-template-title"));
}

#[test]
fn a_template_can_have_it_all_in_the_middle() {
    // #479.
    let word = template("certificate", &ExportFormat::Docx);
    let document = text(&word, "word/document.xml");
    let line = |words: &str| {
        let mut lines = document.split("<w:p>");
        lines.find(|p| p.contains(words)).unwrap()
    };
    for words in ["Certificate of", "Ada Barrow", "took part", "Rosa Vale"] {
        assert!(line(words).contains("<w:jc w:val=\"center\"/>"), "{words}");
    }
    // The name is as large as on the page.
    assert!(line("Ada Barrow").contains("w:val=\"Own-template-name\""));
    assert!(style(&word, "Own-template-name").contains("<w:sz w:val=\"73\"/>"));

    // LaTeX has the title in the middle itself, and a line that ends early
    // is no further to the left (#480).
    let latex = text(&template("certificate", &ExportFormat::Latex), "main.tex");
    let words = latex.split("\\maketitle").nth(1).unwrap();
    assert!(words.trim_start().starts_with("\\begin{center}"), "{latex}");
    assert!(
        words.contains("Rosa Vale\\linebreak Harbour master"),
        "{latex}"
    );
}

/// What is in the first tables with a colour behind them in `document`, each
/// with its colour.
fn panels(document: &str) -> Vec<(&str, &str)> {
    let cells = document.split("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"");
    let cells = cells
        .skip(1)
        .map(|c| (&c[..6], c.split("</w:tc>").next().unwrap()));
    cells.collect()
}

#[test]
fn the_panels_a_template_stands_words_on_are_there() {
    let word = |name| text(&template(name, &ExportFormat::Docx), "word/document.xml");
    let report = word("report");
    let [("EEF2F5", summary)] = panels(&report)[..] else {
        panic!("{report}");
    };
    // The heading is the template's own, and has the panel's room over it.
    assert!(summary.contains("Summary") && summary.contains("Most falls"));
    assert!(summary.contains("<w:spacing w:before=\"0\"/>"));
    assert!(!summary.contains("What five years"), "{summary}");

    // Two slots on one dark panel, whose words stay light.
    let briefing = word("briefing");
    let [("0B3C49", title), (_, points)] = panels(&briefing)[..] else {
        panic!("{briefing}");
    };
    assert!(title.contains("A night ferry") && title.contains("harbour board"));
    assert_eq!(title.matches("<w:color w:val=\"FFFFFF\"/>").count(), 2);
    assert!(points.contains("Key points") && points.contains("38 passengers"));
    assert!(!points.contains("w:color w:val"), "{points}");
}

#[test]
fn two_slots_next_to_each_other_on_a_panel_stay_so() {
    let document = text(
        &template("newsletter", &ExportFormat::Docx),
        "word/document.xml",
    );
    let [("F3F1EA", dates), ("F3F1EA", contact)] = panels(&document)[..] else {
        panic!("{document}");
    };
    assert!(dates.contains("Dates") && dates.contains("beach clean"));
    assert!(contact.contains("Get in touch") && contact.contains("Send news"));
    // It runs across both columns, and is the last thing in the file: an
    // empty section after it would be a page of its own.
    let end = document.rsplit("</w:tbl>").next().unwrap();
    assert_eq!(end.matches("<w:sectPr>").count(), 1, "{end}");
    assert!(!end.contains("w:num=\"2\""), "{end}");
}

#[test]
fn what_stands_on_a_panel_after_the_writing_is_there_too() {
    let document = text(
        &template("minutes", &ExportFormat::Docx),
        "word/document.xml",
    );
    let (_, actions) = document.split_once("<w:shd").unwrap();
    let actions = actions.split("Next meeting").next().unwrap();
    assert!(actions.contains("Actions") && actions.contains("Ada Quay"));
}

#[test]
fn a_web_page_has_the_panels_too() {
    let root = tempfile::tempdir().unwrap();
    let all = common::templates(root.path());
    let (_, folder, _) = all.iter().find(|(n, ..)| n == "briefing").unwrap();
    let mut compiler = Compiler::open(&Location::find(folder).unwrap()).unwrap();
    let page = compiler.export(&ExportFormat::Html).unwrap().remove(0);
    let page = String::from_utf8(page).unwrap();
    let panels: Vec<&str> = page.split("class=\"template-panel\"").skip(1).collect();
    assert_eq!(panels.len(), 2);
    assert!(panels[0].starts_with(" style=\"background: #0b3c49\""));
    assert!(panels[0].contains("color: #ffffff"));
    // Only an export that needs them has the marks.
    assert!(!page.contains("data-slot") && !page.contains("data-front"));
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

/// Issue #556.
#[test]
fn a_thesis_has_its_title_page_and_two_sorts_of_numbers_in_word() {
    let files = template("thesis", &ExportFormat::Docx);
    let document = text(&files, "word/document.xml");
    let title = "<w:pStyle w:val=\"Title\"/><w:jc w:val=\"center\"/>";
    assert!(document.contains(title), "{document}");
    let sections: Vec<&str> = document.split("<w:sectPr>").collect();
    let [_, front, chapters, end] = sections[..] else {
        panic!("{} sections", sections.len());
    };
    let settings = |after: &str| after.split("</w:sectPr>").next().unwrap().to_owned();
    let (cover, front, chapters) = (settings(front), settings(chapters), settings(end));
    assert!(!cover.contains("w:footerReference"), "{cover}");
    let roman = "<w:pgNumType w:fmt=\"lowerRoman\" w:start=\"1\"/>";
    assert!(front.contains(roman), "{front}");
    assert!(front.contains("w:footerReference"), "{front}");
    assert!(chapters.contains("w:start=\"1\"") && !chapters.contains(roman));
    let new_page = |words: &str| {
        // Not where the contents have them.
        let before = &document[..document.rfind(words).unwrap()];
        before[before.rfind("<w:p>").unwrap()..].contains("<w:pageBreakBefore/>")
    };
    assert!(new_page("Acknowledgements") && new_page("Methods"));
}

/// Issue #556.
#[test]
fn parts_of_a_template_stand_next_to_each_other_in_word() {
    let row = |name: &str, first: &str, last: &str| {
        let document = text(&template(name, &ExportFormat::Docx), "word/document.xml");
        let rows = document.split("<w:tr>").skip(1);
        let mut rows = rows.map(|r| r.split("</w:tr>").next().unwrap());
        let row = rows.find(|r| r.contains(first));
        let row = row.unwrap_or_else(|| panic!("no {first} in {name}"));
        let cells: Vec<&str> = row.split("<w:tc>").skip(1).collect();
        assert!(cells.last().unwrap().contains(last), "{row}");
        cells.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>()
    };
    row("invoice", "Invoice", "Ashdown Joinery");
    row("invoice", "The Harbour Office", "Invoice number");
    let briefing = row("briefing", "Key points", "What is needed");
    assert!(briefing[0].contains("w:fill="), "{}", briefing[0]);
    let framed = briefing.last().unwrap();
    assert!(framed.contains("<w:tcBorders><w:top"), "{framed}");
    // A place to sign has a line over it.
    let signed = row("certificate", "Rosa Vale", "4 March 2026");
    assert!(signed[0].contains("<w:tcBorders><w:top"), "{}", signed[0]);
    let leaflet = row("leaflet", "Did you know?", "Walk the");
    assert!(leaflet.concat().contains("<w:vAlign w:val=\"bottom\"/>"));
}

/// Issue #556.
#[test]
fn words_headings_look_as_a_template_has_them() {
    let cv = template("cv", &ExportFormat::Docx);
    let heading = style(&cv, "Heading1");
    assert!(heading.contains("<w:pBdr><w:bottom"), "{heading}");
    let play = template("play", &ExportFormat::Docx);
    let heading = style(&play, "Heading1");
    assert!(heading.contains("<w:jc w:val=\"center\"/>"), "{heading}");
    // Its numbers are at the top.
    assert!(play.keys().any(|name| name.starts_with("word/header")));
}
