// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a table and the colours behind its cells are in every export
//! (issue #416).

use std::io::{Cursor, Read};

use quoin_compile::check::Problem;
use quoin_compile::{Compiler, ExportFormat, Location};

const TABLE: &str = "#table(\n  columns: (1fr, 2fr),\n  stroke: (x: none, y: 0.5pt),\n  fill: (_, y) => if y > 0 and calc.even(y) { luma(242) },\n  table.header[Boat][Trips],\n  [Ada], [4],\n  [Bea], table.cell(fill: rgb(\"#fff2b8\"))[7],\n)\n";
const PLAIN: &str = "#table(columns: 2, table.header[Boat][Trips], [Ada], [4])\n";
const SIGN: &str = "#table(\n  columns: (auto, 1fr),\n  rows: 2.2em,\n  align: bottom,\n  stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },\n  [Signed], [],\n  [Name], [],\n)\n";

/// `text` exported, and from a zip the part whose name ends in `part`.
fn export(text: &str, format: &ExportFormat, part: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    if part.is_empty() {
        return String::from_utf8(file).unwrap();
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = String::new();
    for n in 0..zip.len() {
        let mut file = zip.by_index(n).unwrap();
        if file.name().unwrap().ends_with(part) {
            file.read_to_string(&mut out).unwrap();
        }
    }
    out
}

#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part} in {text}");
    }
}

#[test]
fn word_has_the_lines_and_colours() {
    let word = export(TABLE, &ExportFormat::Docx, "word/document.xml");
    has(
        &word,
        &[
            "<w:insideH w:val=\"single\"",
            "<w:insideV w:val=\"nil\"/>",
            "w:fill=\"F2F2F2\"",
            "w:fill=\"FFF2B8\"",
        ],
    );
    let sign = export(SIGN, &ExportFormat::Docx, "word/document.xml");
    has(
        &sign,
        &[
            "<w:tcBorders>",
            "<w:vAlign w:val=\"bottom\"/>",
            "<w:trHeight",
        ],
    );
    let plain = export(PLAIN, &ExportFormat::Docx, "word/document.xml");
    assert!(
        !plain.contains("<w:tcBorders>") && !plain.contains("w:fill="),
        "{plain}"
    );
}

#[test]
fn latex_has_the_lines_and_colours() {
    let latex = export(TABLE, &ExportFormat::Latex, "main.tex");
    has(
        &latex,
        &[
            "\\hline",
            "\\cellcolor[HTML]{F2F2F2}",
            "\\cellcolor[HTML]{FFF2B8}",
            "colortbl",
        ],
    );
    let sign = export(SIGN, &ExportFormat::Latex, "main.tex");
    has(&sign, &["\\cline{2-2}"]);
    let plain = export(PLAIN, &ExportFormat::Latex, "main.tex");
    assert!(!plain.contains("colortbl"), "{plain}");
}

#[test]
fn web_pages_books_and_slides_have_the_lines_and_colours() {
    for (format, part) in [(ExportFormat::Html, ""), (ExportFormat::Epub, ".xhtml")] {
        let page = export(TABLE, &format, part);
        has(
            &page,
            &[
                "background: #f2f2f2",
                "background: #fff2b8",
                "border-bottom",
            ],
        );
        // What says so on the way there is gone.
        for left in ["data-lines", "data-fill", "data-columns", "data-cells"] {
            assert!(!page.contains(left), "{left} in {page}");
        }
    }
    let slides = export(
        &format!("= Boats\n\n{TABLE}"),
        &ExportFormat::Pptx,
        "slides/slide1.xml",
    );
    has(&slides, &["FFF2B8", "F2F2F2", "<a:lnB"]);
}

#[test]
fn places_to_sign_need_no_header_row() {
    let found = |text: &str| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.typ"), text).unwrap();
        let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
        compiler.compile(&Default::default());
        compiler
            .findings()
            .iter()
            .any(|f| f.problem == Problem::TableHeader)
    };
    assert!(!found(SIGN));
    let people = ["Ada", "Bea"].map(String::from);
    let words = ["Signed", "Date"].map(String::from);
    let two = quoin_source::signing_markup(&people, &words).unwrap();
    assert!(!found(&two), "{two}");
    assert!(found("#table(columns: 2, [Ada], [4], [Bea], [7])\n"));
}

/// Numbers at the right under bold headings, and one cell that is not.
const NUMBERS: &str = "#show table: it => { show table.cell.where(y: 0): strong; it }\n#table(\n  columns: (1fr, auto),\n  align: (left, right),\n  table.header[Boat][Trips],\n  [Ada], [4],\n  [Bea], [7],\n  table.cell(align: center)[Cyd], table.cell(align: left)[none],\n)\n";

#[test]
fn headings_stand_where_their_column_does() {
    let page = export(NUMBERS, &ExportFormat::Html, "");
    has(
        &page,
        &["<th style=\"text-align: right\"><strong>Trips</strong></th>"],
    );
    let word = export(NUMBERS, &ExportFormat::Docx, "word/document.xml");
    let trips = &word[..word.find("Trips").unwrap()];
    let paragraph = &trips[trips.rfind("<w:p>").unwrap()..];
    has(paragraph, &["<w:jc w:val=\"right\"/>", "<w:b/>"]);
    let latex = export(NUMBERS, &ExportFormat::Latex, "main.tex");
    has(
        &latex,
        &[
            "{Xr}",
            "\\textbf{Boat} & \\textbf{Trips} \\\\",
            "Ada & 4 \\\\",
            "\\centering\\arraybackslash Cyd & \\multicolumn{1}{l}{none} \\\\",
        ],
    );
}

#[test]
fn pictures_are_no_wider_than_their_cell() {
    // #420. The first has a caption, and the words of the second row stand
    // beside a picture in a table with a caption.
    let picture = "bytes(\"<svg xmlns='http://www.w3.org/2000/svg' width='900' height='300'/>\")";
    let two =
        format!("#table(columns: (1fr, 1fr), [#figure(image({picture}), caption: [L])], [R])");
    let in_figure = format!(
        "\n\n#figure(table(columns: 2, [Low #image({picture}, width: 4cm)], [Slow]), caption: [T])"
    );
    let word = export(
        &(two + &in_figure),
        &ExportFormat::Docx,
        "word/document.xml",
    );
    let widths = word.split("<wp:extent cx=\"").skip(1);
    let widths: Vec<u64> = widths
        .map(|w| w.split('"').next().unwrap().parse().unwrap())
        .collect();
    let columns = word.split("<w:gridCol w:w=\"").nth(1).unwrap();
    let column: u64 = columns.split('"').next().unwrap().parse().unwrap();
    // A twentieth of a point is 635 of Word's units, and 108 stay free at
    // each side.
    assert_eq!(widths, [(column - 216) * 635, 1_440_000]);
    // The words before it are not in the middle, as a figure's picture is.
    let low = word.split("<w:p>").find(|p| p.contains(">Low")).unwrap();
    assert!(!low.contains("Figure"), "{low}");

    let latex = "#table(columns: 2, [Ada], [#image(\"a.svg\", alt: \"Ada\", width: 4cm)])";
    let latex = export(
        &latex.replace("\"a.svg\"", picture),
        &ExportFormat::Latex,
        "main.tex",
    );
    // At the top of its row, as on the pages.
    has(
        &latex,
        &[
            "Ada & \\raisebox{\\dimexpr\\ht\\strutbox-\\height\\relax}{\\includegraphics[",
            ",alt={Ada}]{pictures/picture1.png}}%",
        ],
    );
}

#[test]
fn a_table_that_takes_part_of_the_width_does_so_everywhere() {
    let part = "#figure(table(columns: (45%, 15%), [Ada], [4]))\n";
    let web = export(part, &ExportFormat::Html, "");
    has(&web, &["width: 75.0%", "width: 25.0%", "width: 60.0%"]);
    let latex = export(part, &ExportFormat::Latex, "main.tex");
    has(
        &latex,
        &[
            "{0.600\\linewidth}",
            "\\hsize=1.500\\hsize\\linewidth=\\hsize",
        ],
    );
    let word = export(part, &ExportFormat::Docx, "word/document.xml");
    let columns = word.split("<w:gridCol w:w=\"").skip(1);
    let columns: Vec<f64> = columns
        .map(|c| c[..c.find('"').unwrap()].parse().unwrap())
        .collect();
    assert_eq!(columns.len(), 2, "{word}");
    assert!((columns[0] / columns[1] - 3.0).abs() < 0.01, "{columns:?}");
    // A4 with the usual margins.
    let share = (columns[0] + columns[1]) / 9070.0;
    assert!((share - 0.6).abs() < 0.03, "{columns:?}");
    let whole = export(TABLE, &ExportFormat::Latex, "main.tex");
    has(&whole, &["{tabularx}{\\linewidth}"]);
}

#[test]
fn latex_keeps_a_table_as_narrow_as_its_words() {
    let latex = |cells: &str| {
        let text = format!("#table(columns: 2, table.header[Boat][Trips], {cells})\n");
        export(&text, &ExportFormat::Latex, "main.tex")
    };
    let short = latex("[Ada], table.cell(align: right)[4]");
    has(&short, &["\\begin{tabular}{lr}", "\\end{tabular}"]);
    // Words that need more than a line, and a list, are in columns that wrap.
    let long = "[Ada], [Went out twice before noon and once more in the evening]";
    for cells in [long, "[Ada], [- One\n- Two]", "[Ada \\ Bea], [4]"] {
        has(&latex(cells), &["\\begin{tabularx}{\\linewidth}{XX}"]);
    }
    // One that lies over two columns is as wide as they are, in a table that
    // takes part of the width.
    let over = "#table(columns: (30%, 30%), table.cell(colspan: 2)[Boats], [Ada], [4])\n";
    let over = export(over, &ExportFormat::Latex, "main.tex");
    has(&over, &["{0.600\\linewidth}", "\\linewidth*600/1000"]);
}

#[test]
fn words_on_their_side_are_so_everywhere() {
    // #542.
    let text = "= Risks\n\n#table(\n  columns: (1fr, auto, auto),\n  table.header[Hazard][#rotate(-90deg, reflow: true)[Likelihood]][#rotate(90deg, reflow: true)[Two \\ lines]],\n  [Fire], [5], [10],\n)\n";
    let word = export(text, &ExportFormat::Docx, "word/document.xml");
    has(
        &word,
        &[
            "<w:textDirection w:val=\"btLr\"/>",
            "<w:textDirection w:val=\"tbRl\"/>",
            // Word does not make the row higher for them.
            "<w:trHeight",
        ],
    );
    let latex = export(text, &ExportFormat::Latex, "main.tex");
    has(
        &latex,
        &[
            "\\rotatebox{90}{",
            "\\rotatebox{-90}{",
            "\\begin{varwidth}",
            "\\usepackage{varwidth}",
        ],
    );
    let slides = export(text, &ExportFormat::Pptx, "slides/slide1.xml");
    has(&slides, &["vert=\"vert270\"", "vert=\"vert\""]);
    for (format, part) in [(ExportFormat::Html, ""), (ExportFormat::Epub, ".xhtml")] {
        let page = export(text, &format, part);
        has(&page, &["writing-mode: vertical-rl", "rotate(180deg)"]);
        assert!(!page.contains("data-turned"), "{page}");
    }
}
