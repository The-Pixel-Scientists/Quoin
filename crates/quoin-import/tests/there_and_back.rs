// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document that goes out to Word or LaTeX and comes back in is still the
//! document.

mod common;

use std::io::Cursor;

use common::{Folder, check};
use quoin_compile::{Compiler, ExportFormat, Location};
use quoin_import::{Imported, import};

const WORKS: &str = "@book{vale2019,\n  author = {Vale, Rosa and Okoro, Ngozi},\n  title = {Tides},\n  publisher = {Quay Press},\n  year = {2019},\n}\n@article{love:1843,\n  author = {Lovelace, Ada},\n  title = {A Sketch},\n  journal = {Memoirs},\n  volume = {3},\n  pages = {666--731},\n  date = {1843},\n  doi = {10.1000/xyz},\n}\n";

const STYLES: &str = "#let hanging-indent(body) = block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() })\n";

const HUNG: &str = "#let hanging-indent-2(body) = pad(left: 1.27cm, block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() }))\n";

const NOTE: &str = "#let note(body) = block(width: 100%, inset: 8pt, fill: rgb(\"#eaf2fb\"), stroke: (left: 2pt + rgb(\"#0b62c4\")), body)\n";

const PLAY: &str = "#let who(body) = block(width: 100%, align(center, text(weight: \"bold\", body))) // next: speech\n\
    #let speech(body) = pad(left: 1cm, block(width: 100%, body)) // next: who\n\
    #let aside(body) = block(width: 100%, text(style: \"italic\", body)) // next: none\n";

fn there_and_back(text: &str) -> Imported {
    by_way_of(&ExportFormat::Docx, text)
}

fn by_way_of(format: &ExportFormat, text: &str) -> Imported {
    let folder = Folder::new();
    folder.write("main.typ", text.as_bytes());
    folder.write("works.bib", WORKS.as_bytes());
    folder.write(
        "quoin-styles.typ",
        [STYLES, HUNG, NOTE, PLAY].concat().as_bytes(),
    );
    let picture = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"300\" height=\"200\"/>";
    folder.write("a.svg", picture.as_bytes());
    let place = Location::find(&folder.path("main.typ")).unwrap();
    let mut document = Compiler::open(&place).unwrap();
    document.compile(&Default::default());
    let file = document.export(format).unwrap().remove(0);
    let report = match format {
        ExportFormat::Docx => {
            folder.write("report.docx", &file);
            folder.path("report.docx")
        }
        _ => {
            let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
            zip.extract(folder.path("tex")).unwrap();
            folder.path("tex/main.tex")
        }
    };
    let imported = import(&report).unwrap();
    check(&imported);
    assert_eq!(imported.notes, Vec::<String>::new());
    imported
}

/// Without the settings, which an import writes its own way.
fn words(imported: &Imported) -> String {
    let blocks = imported.main.split("\n\n");
    let blocks: Vec<&str> = blocks.skip_while(|b| b.starts_with("#set ")).collect();
    blocks.join("\n\n").trim_end().to_string()
}

#[test]
fn references_typed_by_hand_keep_their_hanging_indent() {
    let words = "= References\n\n#hanging-indent[Smith, J. (1998) _Herring_. York: Harbour Press.]\n\n#hanging-indent[Vale, R. (2004) Fishwives.]\n\nLast words.\n";
    let text = format!("#import \"/quoin-styles.typ\": hanging-indent\n\n{words}");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let at = imported.main.find("= References").unwrap();
        assert_eq!(imported.main[at..], *words, "{format:?}");
        let own = imported.files.iter().find(|(p, _)| p == "quoin-styles.typ");
        let own = String::from_utf8(own.unwrap().1.clone()).unwrap();
        assert!(own.contains(STYLES), "{own}");
    }
}

#[test]
fn tables_have_the_same_lines_and_colours() {
    let text = "#table(\n  columns: (1fr, 1fr),\n  stroke: (x: none, y: 0.5pt),\n  fill: (_, y) => if y > 0 and calc.even(y) { luma(242) },\n  table.header[Boat][Trips],\n  [Ada], [4],\n  [Bea], [7],\n)";
    assert_eq!(words(&there_and_back(text)), text);
    let sum = "#table(\n  columns: (1fr, 1fr),\n  stroke: none,\n  [Boat], [4],\n  table.cell(stroke: (bottom: 0.5pt))[Oars], table.cell(stroke: (bottom: 0.5pt), fill: rgb(\"#fff2b8\"))[2],\n  [Both], [6],\n)";
    assert_eq!(words(&there_and_back(sum)), sum);
    // Lines to write on have one setting for them all.
    let sign = "#table(\n  columns: (1fr, 1fr),\n  align: left + bottom,\n  stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },\n  [Signed], [],\n  [Paid], table.cell(fill: rgb(\"#fff2b8\"))[],\n)";
    assert_eq!(words(&there_and_back(sign)), sign);
}

#[test]
fn words_on_their_side_and_the_colours_of_cells_stay() {
    // #542.
    let cells = [
        "table.header[Hazard][#rotate(-90deg, reflow: true)[Likely]][#rotate(90deg, reflow: true)[Rating]]",
        "table.cell(rowspan: 2)[#rotate(-90deg, reflow: true)[All *of* it]], [5], table.cell(fill: rgb(\"#ff4136\"))[#rotate(-90deg, reflow: true)[High]]",
        "[Two \\ lines], table.cell(fill: rgb(\"#ffc000\"))[9]",
    ];
    let text = format!(
        "#table(\n  columns: (1fr, 1fr, 1fr),\n  {},\n)",
        cells.join(",\n  ")
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let back = words(&by_way_of(&format, &text));
        for row in cells {
            assert!(back.contains(row), "{format:?}: no {row} in {back}");
        }
    }
}

#[test]
fn pictures_stay_at_their_sides() {
    // #545.
    let text = "#align(center, image(\"a.svg\", alt: \"A\"))\n\n#align(right, image(\"a.svg\", alt: \"A\"))\n\n#image(\"a.svg\", alt: \"A\")";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let back = words(&by_way_of(&format, text));
        let starts: Vec<_> = back.lines().filter(|l| !l.is_empty()).collect();
        let sides = ["#align(center, image(", "#align(right, image(", "#image("];
        assert_eq!(starts.len(), 3, "{back}");
        for (line, side) in starts.iter().zip(sides) {
            assert!(line.starts_with(side), "{format:?} {line}");
        }
    }
}

#[test]
fn pictures_stay_in_their_steps() {
    // #420.
    let text = "+ Open\n\n  #image(\"a.svg\", alt: \"A\", width: 4cm)\n+ Choose\n\n  Then wait\n\n  - Early\n\n    #image(\"a.svg\", alt: \"A\", width: 2cm)\n  - Late\n+ Pay\n\n  #figure(\n    image(\"a.svg\", alt: \"A\", width: 4cm),\n    caption: [Paid],\n  )";
    let back = words(&there_and_back(text));
    let file = back.split('"').nth(1).unwrap();
    assert_eq!(back.replace(file, "a.svg"), text);
}

#[test]
fn pictures_stay_in_their_cells() {
    // #420.
    let text = "#table(\n  columns: (1fr, 1fr),\n  [Ada], [#image(\"a.svg\", alt: \"A\", width: 4cm)],\n  [Bea], [Low\n\n    #image(\"a.svg\", alt: \"A\", width: 2cm)],\n)";
    let text = text.replace("\"A\"", "\"Low {tide, 4]\"");
    let back = words(&there_and_back(&text));
    assert!(back.contains("[Ada], [#image("), "{back}");
    assert!(back.contains("Low\n\n    #image("), "{back}");
    for width in ["width: 4cm", "width: 2cm"] {
        let picture = format!("alt: \"Low {{tide, 4]\", {width})");
        assert!(back.contains(&picture), "no {picture} in {back}");
    }
    let from_latex = words(&by_way_of(&ExportFormat::Latex, &text));
    // A centimetre is 28.35 points, and LaTeX's points are a little smaller.
    let from_latex = from_latex.replace("3.99cm", "4cm").replace("1.99cm", "2cm");
    assert_eq!(from_latex, back);
}

#[test]
fn there_are_still_lines_to_write_on() {
    // #423.
    let blank = format!("#{}", quoin_source::BLANK);
    let text = format!(
        "Name: {blank} Date: {blank}\n\n+ Why? \\ {blank} \\ {blank}\n+ How? {blank}\n\n{blank} \\ {blank}\n\nThe end"
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert_eq!(words(&by_way_of(&format, &text)), text);
    }
}

#[test]
fn words_at_both_sides_of_a_line_stay_there() {
    // #424.
    let text = "*Harbour master* #h(1fr) 2019 to 2024\n\n+ Why? #h(1fr) \\[3 marks\\]\n+ How? \\ #h(1fr) \\[4 marks\\]\n\nLeft #h(1fr) Middle #h(1fr) Right \\ One #h(1fr) two\n\n#h(1fr) Alone #h(1fr)";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert_eq!(words(&by_way_of(&format, text)), text);
    }
}

#[test]
fn dots_before_a_price_stay_there() {
    // #485.
    let dots = "#box(width: 1fr, repeat(gap: 0.2em)[.])";
    let text = format!(
        "Soup {dots} £5\n\n- *Fish* {dots} £9\n- Pie \\ with chips {dots} £8\n\nTea #h(1fr) £2"
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert_eq!(words(&by_way_of(&format, &text)), text);
    }
}

#[test]
fn citations_are_still_citations() {
    let text = "= Tides\n\nIt is known @vale2019[p. 14]. Others agree @love:1843 @vale2019[chapter 2]. As #cite(<vale2019>, form: \"prose\") say, tides vary, @love:1843[and so on]. In #cite(<vale2019>, form: \"year\") @love:1843 #cite(<vale2019>, form: \"prose\").\n\n#bibliography(\"works.bib\", title: none, style: \"apa\")\n";
    let imported = there_and_back(text);
    assert_eq!(
        words(&imported),
        "= Tides\n\nIt is known #cite(<vale2019>, supplement: [p. 14]). Others agree #cite(<love:1843>)#cite(<vale2019>, supplement: [ch. 2]). As #cite(<vale2019>, form: \"prose\") say, tides vary, #cite(<love:1843>, supplement: [and so on]). In #cite(<vale2019>, form: \"year\")#cite(<love:1843>)#cite(<vale2019>, form: \"prose\").\n\n#bibliography(\"references.bib\", title: none, style: \"apa\")"
    );
    let works = &imported.files.iter().find(|f| f.0 == "references.bib");
    let works = std::str::from_utf8(&works.unwrap().1).unwrap();
    for part in [
        "@book{vale2019,",
        "@article{love:1843,",
        "{Vale}, Rosa and {Okoro}, Ngozi",
        "Quay Press",
        "date = {1843}",
        "666--731",
        "10.1000/xyz",
    ] {
        assert!(works.contains(part), "{part}: {works}");
    }
}

#[test]
fn a_document_that_runs_from_the_right_keeps_its_language_and_sides() {
    let text = "#set page(numbering: \"1\", number-align: left, header: [נמל הצפון])\n#set text(lang: \"he\")\n\n= מבוא\n\nהמעבורת מאחרת.\n\n#align(center)[במרכז]\n\n#align(left)[בצד שמאל]\n\n#align(left)[On the left]\n\nWhere all lines start\n\n#table(columns: 2, align: (auto, left), [גאות], [4])\n";
    let after = &text[text.find("= ").unwrap()..text.find("#table").unwrap()];
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, text);
        let main = &imported.main;
        assert!(words(&imported).starts_with(after), "{main}");
        assert!(main.contains("#set text(lang: \"he\""), "{main}");
        assert!(main.contains("align: (auto, left)"), "{main}");
        if matches!(format, ExportFormat::Docx) {
            assert!(main.contains("number-align: left"), "{main}");
        }
    }
}

#[test]
fn lines_small_capitals_and_the_depth_of_the_contents_are_kept() {
    let text = "#set document(title: \"Tides\", author: (\"Ada\", \"Bo\"))\n\n#outline(depth: 1)\n\n= One\n\nIn #smallcaps[small] letters.\n\n#line(length: 100%)\n\n== Two\n\nWords.\n";
    let imported = there_and_back(text);
    assert_eq!(
        words(&imported),
        "#outline(depth: 1)\n\n= One\n\nIn #smallcaps[small] letters.\n\n#line(length: 100%)\n\n== Two\n\nWords."
    );
    assert!(imported.main.contains("author: (\"Ada\", \"Bo\")"));
}

#[test]
fn a_figure_with_no_caption_does_not_disturb_the_next() {
    let text = "#figure(table(columns: 1, [a]), caption: [One])\n\n#figure(table(columns: 1, [b]))\n\n#figure(table(columns: 1, [c]), caption: [Three]) <three>\n\n@three\n";
    let main = there_and_back(text).main;
    assert!(main.contains("caption: [Three],\n) <fig-three>"), "{main}");
    assert!(main.contains("#ref(<fig-three>)"), "{main}");
}

#[test]
fn numbers_and_what_points_to_them_are_kept() {
    let text = "#set heading(numbering: \"I.1)\")\n\n#outline(title: [Every table], target: figure.where(kind: table))\n\n#outline(title: none, target: figure.where(kind: table))\n\n#outline()\n\n= One <one>\n\nSee @one, @under, @more, @boats and #ref(<boats>, supplement: none).\n\n== Under <under>\n\n#figure(\n  table(columns: 2, [a], [b]),\n  caption: [Boats],\n) <boats>\n\n#figure(table[a], kind: \"map\", supplement: [Map], caption: [Two]) <map>\n\nSee @map.\n\n#outline(title: none, target: figure.where(kind: \"map\"))\n\n#heading(numbering: none)[Aside]\n\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n= More <more>\n";
    let imported = there_and_back(text);
    assert!(imported.main.contains("#set heading(numbering: \"I.1)\")"));
    assert_eq!(
        words(&imported),
        "#outline(title: [Every table], target: figure.where(kind: table))\n\n#outline(title: none, target: figure.where(kind: table))\n\n#outline()\n\n= One <one>\n\nSee #ref(<one>), #ref(<under>), #ref(<more>), #ref(<fig-boats>) and #ref(<fig-boats>, supplement: none).\n\n== Under <under>\n\n#figure(\n  table(\n    columns: (1fr, 1fr),\n    [a], [b],\n  ),\n  caption: [Boats],\n) <fig-boats>\n\n#figure(\n  table(\n    columns: (1fr,),\n    [a],\n  ),\n  caption: [Two],\n  kind: \"map\",\n  supplement: [Map],\n) <fig-two>\n\nSee #ref(<fig-two>).\n\n#outline(title: none, target: figure.where(kind: \"map\"))\n\n= Aside <unnumbered>\n\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n= More <more>"
    );
}

#[test]
fn latex_keeps_numbers_lists_and_citations() {
    let text = "#set heading(numbering: \"I.a\")\n\n#outline(title: [Maps here], target: figure.where(kind: \"map\"))\n\n= One <one>\n\n== Under <under>\n\nSee @one, @under, @sea and @code.\n\n#figure(\n  table(\n    columns: 2,\n    table.header[*Harbour*][Depth],\n    [Quay#footnote[At low tide.]], [3],\n  ),\n  caption: [Boats],\n) <boats>\n\n#figure([The sea], kind: \"map\", supplement: [Map], caption: [Sea]) <sea>\n\n#figure(```py\nx = 1\n```, caption: [Code]) <code>\n\n+ First\n5. Fifth\n\nIt is #highlight[known] @vale2019[p. 14] @love:1843[p. 2]. In #cite(<vale2019>, form: \"year\"), #cite(<love:1843>, form: \"author\") and #cite(<vale2019>, form: \"prose\").\n\n#heading(numbering: none)[Works]\n\n#bibliography(\"works.bib\", title: none, style: \"apa\")\n";
    let imported = by_way_of(&ExportFormat::Latex, text);
    assert!(imported.main.contains("#set heading(numbering: \"I.a\")"));
    assert_eq!(
        words(&imported),
        "#outline(title: [Maps here], target: figure.where(kind: \"map\"))\n\n= One <one>\n\n== Under <under>\n\nSee #ref(<one>), #ref(<under>), #ref(<sea>) and #ref(<code>).\n\n#figure(\n  table(\n    columns: 2,\n    table.header[Harbour][Depth],\n    [Quay#footnote[At low tide.]], [3],\n  ),\n  caption: [Boats],\n)\n\n#figure(\n  [The sea],\n  caption: [Sea],\n  kind: \"map\",\n  supplement: [Map],\n) <sea>\n\n#figure(\n  [```\n  x = 1\n  ```],\n  caption: [Code],\n  kind: raw,\n) <code>\n\n+ First\n5. Fifth\n\nIt is #highlight[known] #cite(<vale2019>, supplement: [p. 14])#cite(<love:1843>, supplement: [p. 2]). In #cite(<vale2019>, form: \"year\"), #cite(<love:1843>, form: \"author\") and #cite(<vale2019>, form: \"prose\").\n\n= Works <unnumbered>\n\n#bibliography(\"references.bib\", title: none, style: \"apa\")"
    );
}

#[test]
fn latex_keeps_wide_pages_and_merged_cells() {
    let text = "Up.\n\n#set page(flipped: true)\n\n#table(\n  columns: (1fr, 1fr, 1fr),\n  align: (left, center, right),\n  table.header[Harbour][Side][Boats],\n  table.cell(rowspan: 2)[North], [East], [42],\n  [West], [17],\n  table.cell(colspan: 2, rowspan: 2)[Both], [1],\n  [2],\n)\n\n#line(length: 100%)\n\n#set page(flipped: false)\n\nUp again.\n";
    let imported = by_way_of(&ExportFormat::Latex, text);
    assert_eq!(
        words(&imported),
        text.replace("align: (left,", "align: (auto,").trim_end()
    );
}

#[test]
fn words_across_the_pages_are_kept() {
    let text = "#set page(foreground: layout(page => rotate(-45deg, text(size: calc.min(page.width, page.height) * 13%, weight: \"bold\", fill: luma(50%, 20%), \"CONFIDENTIAL\"))))\n\nWords.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, text);
        let mark = "luma(50%, 20%), \"CONFIDENTIAL\"))))";
        assert!(imported.main.contains(mark), "{}", imported.main);
        assert_eq!(words(&imported), "Words.");
    }
}

#[test]
fn columns_numbered_lines_and_a_bare_first_page_are_kept() {
    let text = "#set page(numbering: \"1\", columns: 2, footer: context if here().page() > 1 { align(center, context counter(page).display()) })\n#set par.line(numbering: \"1\")\n\n= One\n\nWords.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, text);
        for part in [
            "columns: 2",
            "numbering: \"1\", footer: context if here().page() > 1 { align(center, context counter(page).display()) }",
            "#set par.line(numbering: \"1\")\n",
        ] {
            assert!(imported.main.contains(part), "{part}\n{}", imported.main);
        }
        assert!(words(&imported).ends_with("= One\n\nWords."));
    }
}

#[test]
fn a_mark_is_on_a_bare_first_page_too() {
    let text = "#set page(header: context if here().page() > 1 { [Tides] }, foreground: layout(page => rotate(-45deg, text(size: calc.min(page.width, page.height) * 27%, weight: \"bold\", fill: luma(50%, 20%), \"DRAFT\"))))\n\nWords.\n";
    let imported = there_and_back(text);
    for part in [
        "header: context if here().page() > 1 { [Tides] }",
        "\"DRAFT\"",
    ] {
        assert!(imported.main.contains(part), "{part}\n{}", imported.main);
    }
}

/// Issue #554.
#[test]
fn captions_above_the_tables_stay_there() {
    let rule = quoin_source::CAPTIONS_ABOVE;
    let table =
        "#figure(\n  table(\n    columns: 2,\n    [Port], [Tide],\n  ),\n  caption: [Tides],\n)";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, &format!("{rule}\n{table}\n")).main;
        assert!(main.contains(rule), "{main}");
        let main = by_way_of(&format, &format!("{table}\n")).main;
        assert!(!main.contains(rule), "{main}");
    }
}

#[test]
fn a_line_under_the_main_headings_stays() {
    let rule = quoin_source::HEADING_LINES;
    let text = format!(
        "{rule}\n#title[Jo]\n\n= Work\n\nTeacher.\n\n== Leeds\n\nMaths.\n\n= School\n\nHull.\n"
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, &text).main;
        assert!(main.contains(rule), "{main}");
        assert!(!main.contains("#line("), "{main}");
        let main = by_way_of(&format, &text.replace(rule, "")).main;
        assert!(!main.contains(rule), "{main}");
    }
}

#[test]
fn a_title_across_the_columns_still_is() {
    let text = "#set page(paper: \"a4\", columns: 2)\n#show title: place.with(top, scope: \"parent\", float: true, clearance: 2em)\n\n#title[Tides]\n\nBefore them.\n\n= One\n\nAfter them.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, text).main;
        assert!(main.contains("columns: 2"), "{main}");
        assert!(main.contains("\n#show title: place.with(top, "), "{main}");
    }
    let inside = text.replace("#show title", "// #show title");
    let main = by_way_of(&ExportFormat::Docx, &inside).main;
    assert!(!main.contains("place.with"), "{main}");
}

#[test]
fn what_runs_across_the_columns_still_does() {
    let text = "#set page(paper: \"a4\", columns: 2)\n\n= Tides\n\nBefore them.\n\n#figure(\n  placement: auto,\n  scope: \"parent\",\n  table(columns: 2, [Port], [Height], [Hull], [4.2]),\n  caption: [Tides by port],\n) <heights>\n\nAfter them.\n\n#figure(\n  table(columns: 2, [Port], [Ships], [Hull], [40]),\n  caption: [Ships by port],\n)\n\nThe end.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, text);
        let main = &imported.main;
        assert!(main.contains("columns: 2"), "{main}");
        assert_eq!(main.matches("scope: \"parent\"").count(), 1, "{main}");
        let [wide, narrow] = ["scope:", "Ships by port"].map(|w| main.find(w).unwrap());
        assert!(wide < main.find("Tides by port").unwrap() && wide < narrow);
    }
    // In a single column there is nothing to say.
    let single = text.replace(", columns: 2)\n", ")\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert!(!by_way_of(&format, &single).main.contains("scope"));
    }
}

#[test]
fn an_article_from_a_template_keeps_its_shape() {
    let starters =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/starters");
    let folder = Folder::new();
    for file in ["lib.typ", "look.toml", "typst.toml"] {
        let from = starters.join("article/template").join(file);
        folder.write(&format!("template/{file}"), &std::fs::read(from).unwrap());
    }
    let kit = std::fs::read(starters.join("kit.typ")).unwrap();
    folder.write("template/kit.typ", &kit);
    let example = std::fs::read(starters.join("article/example.typ")).unwrap();
    folder.write("main.typ", &example);
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let place = Location::find(&folder.path("main.typ")).unwrap();
        let mut document = Compiler::open(&place).unwrap();
        let file = document.export(&format).unwrap().remove(0);
        let report = match format {
            ExportFormat::Docx => {
                folder.write("report.docx", &file);
                folder.path("report.docx")
            }
            _ => {
                let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
                zip.extract(folder.path("tex")).unwrap();
                folder.path("tex/main.tex")
            }
        };
        let main = import(&report).unwrap().main;
        // In Word the names and the abstract run across too (#552).
        let columns = match format {
            ExportFormat::Docx => [
                "left: 1.8cm)",
                "chips\n\n#columns(2, gutter: 2em)[\n\n= Introduction",
            ],
            _ => [
                "left: 1.8cm), columns: 2",
                "#show title: place.with(top, scope: \"parent\"",
            ],
        };
        for part in columns.into_iter().chain([
            "\n\nRobin Ashdown and Sam Okafor, University of Eastmouth\n\n",
            "\n\n*Keywords:* gulls",
        ]) {
            assert!(main.contains(part), "{part} in {main}");
        }
    }
}

#[test]
fn pictures_side_by_side_still_are() {
    let row = "#grid(\n  columns: (1fr, 1fr),\n  gutter: 1em,\n  [#figure(\n    image(\"a.svg\", alt: \"Low\"),\n    caption: [Low water],\n  ) <low>],\n  [#figure(\n    image(\"a.svg\", alt: \"High\"),\n    caption: [High water],\n  ) <high>],\n)";
    let text = format!("Look at @low and @high.\n\n{row}\n\nThe end.\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, &text).main;
        let grid = main.find("#grid(").unwrap_or_else(|| panic!("{main}"));
        let back = &main[grid..];
        assert!(back.starts_with("#grid(\n  columns: (1fr, 1fr),\n  gutter: 1em,\n  [#figure(\n"));
        assert_eq!(back.matches("  ) <").count(), 2, "{main}");
        assert!(!back.contains("width:"), "{main}");
    }
}

/// Indented first lines, and a line across the page (#374).
#[test]
fn indented_first_lines_are_still_indented() {
    let words_of = "= One\n\nAlpha.\n\nBeta.\n\nGamma.\n\n#line(length: 100%)\n\nDelta.";
    let text = format!("#set par(first-line-indent: 1.5em, spacing: 0.65em)\n\n{words_of}\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let says = "first-line-indent: 1.5em, spacing: 0.65em";
        assert!(imported.main.contains(says), "{}", imported.main);
        assert_eq!(words(&imported), words_of);
        let imported = by_way_of(&format, words_of);
        assert!(!imported.main.contains("indent"), "{}", imported.main);
    }
}

/// Those under a heading or a line too (#551).
#[test]
fn first_lines_under_headings_are_still_indented() {
    let long = "The harbour was built in 1840, and the trade that came with it changed the town.";
    let words_of = format!("= One\n\n{long}\n\n= Two\n\n{long}\n\n#line(length: 100%)\n\n{long}");
    let says = "first-line-indent: (amount: 1.5em, all: true), spacing: 0.65em";
    let text = format!("#set par({says})\n\n{words_of}\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        assert!(imported.main.contains(says), "{}", imported.main);
        assert_eq!(words(&imported), words_of);
    }
}

#[test]
fn latex_keeps_the_paper_and_what_runs_along_the_pages() {
    for page in [
        "paper: \"a4\", margin: (x: 2.5cm, y: 2.5cm), numbering: \"1\"",
        "paper: \"us-letter\", margin: (x: 2.5cm, y: 2.5cm), numbering: \"1 of 1\", number-align: right, header: [Harbour Trust]",
        "paper: \"a5\", margin: (top: 2cm, right: 1.5cm, bottom: 2cm, left: 1.8cm), numbering: \"i\", number-align: left",
        "width: 16cm, height: 20cm, margin: (x: 2cm, y: 2cm), header: [Harbour Trust]",
        "paper: \"a4\", flipped: true, margin: (x: 2.5cm, y: 2.5cm)",
    ] {
        let text = format!("#set page({page})\n#set text(size: 12pt)\n\n= Tides\n\nIt is known.\n");
        let main = by_way_of(&ExportFormat::Latex, &text).main;
        let set = main.lines().find(|l| l.starts_with("#set page"));
        assert_eq!(set, Some(format!("#set page({page})").as_str()));
        assert!(main.contains("size: 12pt"), "{main}");
    }
}

#[test]
fn words_stay_right_before_the_number() {
    for (at, edge) in [
        ("top + right", "header: align(right, [Vale "),
        ("center", "footer: align(center, [Page "),
        ("left", "footer: align(left, [Trust \\& Co – page "),
    ] {
        let align = match at {
            "center" => String::new(),
            _ => format!(", number-align: {at}"),
        };
        let page = format!(
            "numbering: \"1 of 1\"{align}, {edge}#context counter(page).display(both: true)]))"
        );
        let text = format!("#set page(paper: \"a4\", {page}\n\n= Tides\n\nIt is known.\n");
        for format in [ExportFormat::Docx, ExportFormat::Latex] {
            let main = by_way_of(&format, &text).main;
            let page = page.replace("\\&", "&");
            assert!(main.contains(&page), "{page}\n{main}");
        }
    }
}

#[test]
fn page_breaks_are_kept() {
    let text = "= One\n\nWords.\n\n#pagebreak()\n\nMore.\n\n#pagebreak(weak: true)\n\n= Two\n\nWords.\n\n= Three\n\nWords.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let words = words(&by_way_of(&format, text));
        assert_eq!(words.matches("\n\n#pagebreak(").count(), 2, "{words}");
        assert!(words.contains("\n\nMore.\n\n#pagebreak("), "{words}");
    }
}

#[test]
fn how_a_list_counts_an_empty_row_and_the_space_before_bold_words_stay() {
    let text = "#set enum(numbering: \"a)\")\n\n+ one\n+ two\n\nNine#strong[ boats].\n\n#table(\n  columns: 2,\n  table.header[*What*][*Who*],\n  [Write], [Ada],\n  [], [],\n)\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, text).main;
        assert!(main.contains("#set enum(numbering: \"a)\")"), "{main}");
        assert!(main.contains("Nine *boats*."), "{main}");
        // In Word it is as high as a line.
        let empty = match format {
            ExportFormat::Docx => "[#v(0.5cm)], [],",
            _ => "[], [],",
        };
        let table = format!("table.header[What][Who],\n  [Write], [Ada],\n  {empty}");
        assert!(main.contains(&table), "{main}");
    }
}

#[test]
fn main_headings_still_start_a_page() {
    let text = format!(
        "{}\n#outline()\n\n= One\n\nWords.\n\n#pagebreak()\n\nMore.\n\n= Two\n\nWords.\n",
        quoin_source::CHAPTERS
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let main = &imported.main;
        assert!(main.contains(quoin_source::CHAPTERS), "{main}");
        assert_eq!(main.matches("#pagebreak(").count(), 1, "{main}");
    }
}

#[test]
fn a_list_to_tick_off_is_still_one() {
    let text = "= Jobs\n\n- ☐ Buy milk\n- ☑ *Mince* pies\n  - ☐ Nested\n- ☐ Last\n\nWords.\n";
    let rule = quoin_source::with_ticks(text.into());
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &rule);
        assert!(imported.main.contains("#show list: it => if"));
        let list = &text[text.find("- ").unwrap()..].trim_end();
        assert!(imported.main.contains(list), "{}", imported.main);
    }
}

#[test]
fn clauses_and_references_to_them_are_still_that() {
    let items = quoin_source::ITEMS;
    let clauses = quoin_source::CLAUSES;
    let words_of = "= Definitions\n\n+ In this agreement:\n  + the Port is the harbour, and <the-port-is-the-harbour-and>\n  + the Buyer is the council.\n+ Days are working days. <days-are-working-days>\n\n= Payment\n\n+ The Buyer pays within ten days, as @days-are-working-days counts them, to the Port of @the-port-is-the-harbour-and.\n+ Late payments cost more.\n\n= Notes\n\n#set enum(full: false, numbering: \"1.\")\n\n+ First\n+ Second <second>\n\nSee item @second.";
    let rule = format!("{items}#set enum(full: true, numbering: {clauses})\n");
    let text = format!("#set heading(numbering: \"1.1\")\n{rule}\n{words_of}\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let main = imported.main.replace("#ref(<", "@").replace(">)", "");
        assert!(main.contains(&rule), "{main}");
        assert!(main.trim_end().ends_with(words_of), "{format:?}\n{main}");
    }
}

#[test]
fn empty_space_is_as_high_as_it_was() {
    let text = "= Award\n\nTo Sam Lowe.\n\n#v(2cm)\n\nFor the ferry.\n\n#v(1fr)\n\nMay 2026.\n";
    let latex = by_way_of(&ExportFormat::Latex, text).main;
    assert!(
        latex.contains("\n\n#v(2cm)\n\nFor the ferry.\n\n#v(1fr)\n\nMay"),
        "{latex}"
    );
    let word = by_way_of(&ExportFormat::Docx, text).main;
    assert!(
        word.contains("\n\n#v(2cm)\n\nFor the ferry.\n\n#v("),
        "{word}"
    );
}

#[test]
fn an_empty_box_to_draw_in_comes_back() {
    // #483.
    let words = "+ Draw it: \\ #box(width: 1fr, height: 4cm, stroke: 0.5pt)\n+ And this.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, words).main;
        assert!(
            main.ends_with(&format!("\n\n{words}")),
            "{format:?}\n{main}"
        );
    }
}

#[test]
fn a_page_in_the_middle_comes_back_with_its_title() {
    // #478.
    let rule = "#show title: set align(center)\n";
    let words =
        "#v(1fr)\n\n#title[Award]\n\n#align(center)[Sam Lowe, \\ of Eastmouth]\n\n#v(1fr)\n";
    let main = by_way_of(&ExportFormat::Latex, &format!("{rule}\n{words}")).main;
    assert!(main.contains(rule), "{main}");
    assert!(main.ends_with(&format!("\n\n{words}")), "{main}");
}

#[test]
fn a_line_round_the_page_is_still_there() {
    use quoin_source::{Config, Document, Frame};

    for frame in Frame::ALL {
        let mut document = Document::open("Awarded to Sam Lowe.\n", Config::default());
        let mut running = document.running();
        running.frame = Some(frame);
        let colour = (frame != Frame::Thin).then(|| "#1f3a5f".to_string());
        running.frame_colour.clone_from(&colour);
        let patch = document.set_running(&running).unwrap();
        document.apply_locked(&patch).unwrap();
        let word = by_way_of(&ExportFormat::Docx, document.source()).main;
        let back = Document::open(&word, Config::default()).running();
        assert_eq!(
            (back.frame, back.frame_colour),
            (Some(frame), colour),
            "{word}"
        );
    }
}

#[test]
fn headings_in_the_middle_stay_there() {
    let text = "#show heading.where(level: 1): set align(center)\n\n#title[Menu]\n\n= To start\n\nSoup.\n\n== Hot\n\n= After\n";
    let imported = by_way_of(&ExportFormat::Docx, text);
    let rules = imported
        .main
        .lines()
        .filter(|l| l.contains("set align(center)"));
    assert_eq!(
        rules.collect::<Vec<_>>(),
        ["#show heading.where(level: 1): set align(center)"]
    );
}

/// Issue #445.
#[test]
fn what_a_book_needs_is_kept() {
    let text =
        "= The quay\n\nRosa walked.\n\n= Night water\n\nIt was late.\n\n= The far side\n\nLand.\n";
    let mut doc = quoin_source::Document::open(text, quoin_source::Config::default());
    let margin = "(inside: 2.5cm, outside: 1.5cm, y: 2cm)";
    for (rule, name, value) in [
        ("page", "margin", margin),
        ("page", "paper", "\"us-trade\""),
        ("chapters", "start a page", "right"),
    ] {
        let patch = doc.set_doc_setting(rule, name, Some(value)).unwrap();
        doc.apply_locked(&patch).unwrap();
    }
    for header in ["", "Rosa Vale"] {
        let mut want = doc.running();
        want.chapter = true;
        want.header = header.into();
        want.numbers = Some("\"1\"".into());
        let patch = doc.set_running(&want).unwrap();
        doc.apply_locked(&patch).unwrap();
        for format in [ExportFormat::Docx, ExportFormat::Latex] {
            let made = by_way_of(&format, doc.source()).main;
            let back = quoin_source::Document::open(&made, quoin_source::Config::default());
            assert_eq!(back.running(), want, "{made}");
            let settings = back.doc_settings();
            assert_eq!(settings.paper.as_deref(), Some("us-trade"), "{made}");
            assert_eq!(settings.margin.as_deref(), Some(margin), "{made}");
            assert_eq!(settings.chapters.as_deref(), Some("right"), "{made}");
        }
    }
}

/// Front matter in i, ii, iii, and the writing from 1 (#447).
#[test]
fn pages_that_count_from_the_start_again_still_do() {
    let words = "= Preface\n\nThank you.\n\n#pagebreak(to: \"odd\")\n#set page(numbering: \"1\")\n#counter(page).update(1)\n#pagebreak(weak: true)\n\n= The quay\n\nWords.\n\n#pagebreak()\n#counter(page).update(20)\n#pagebreak(weak: true)\n\nMore.\n\n#pagebreak(to: \"even\")\n\nLast.";
    let text = format!("#set page(numbering: \"i\")\n\n{words}\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        assert_eq!(self::words(&imported), words);
        let set = imported.main.lines().find(|l| l.starts_with("#set page("));
        assert!(set.unwrap().contains("numbering: \"i\""), "{set:?}");
    }
}

#[test]
fn a_box_round_several_blocks_is_still_round_them() {
    let words = "= Plan\n\n#note[\n\n== What we need\n\nBring *all* of this:\n\n- boots\n- a torch\n\n#figure(\n  table(\n    columns: (1fr, 1fr),\n    [Ada], [4],\n  ),\n  caption: [Boats],\n) <fig-boats>\n\n]\n\nSee #ref(<fig-boats>).\n\n#note[One paragraph.]\n\nLast words.\n";
    let text = format!("#import \"/quoin-styles.typ\": note\n\n{words}");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let at = imported.main.find("= Plan").unwrap();
        // Word has nowhere for the name.
        let name = match format {
            ExportFormat::Docx => "#boxed[",
            _ => "#note[",
        };
        let words = words.replace("#note[", name);
        assert_eq!(imported.main[at..], *words, "{format:?}");
        let look = NOTE.split_once('=').unwrap().1;
        let styles = common::styles(&imported);
        assert!(styles.contains(look), "{format:?}: {styles}");
    }
}

#[test]
fn what_is_kept_on_one_page_still_is() {
    let words = "= Quiz\n\n#block(breakable: false)[\n\nWhich tide is lowest?\n\n+ Neap\n+ Spring\n\n#note[\n\n- One\n\nTwo.\n\n]\n\nThe answer is on page 9.\n\n]\n\n#block(breakable: false)[\n\nAnother.\n\n#table(\n  columns: (1fr, 1fr),\n  [Ada], [4],\n)\n\n]\n\nLast words.\n";
    let text = format!("#import \"/quoin-styles.typ\": note\n\n{words}");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let imported = by_way_of(&format, &text);
        let at = imported.main.find("= Quiz").unwrap();
        let name = match format {
            ExportFormat::Docx => "#boxed[",
            _ => "#note[",
        };
        assert_eq!(
            imported.main[at..],
            *words.replace("#note[", name),
            "{format:?}"
        );
        assert!(imported.main.contains(quoin_source::TOGETHER_FITS));
    }
}

#[test]
fn a_colour_for_the_pages_and_whole_words_come_back() {
    // Issue #458.
    let text = "#set page(paper: \"a4\", fill: rgb(\"#fdf6e3\"))\n#set text(lang: \"en\", region: \"gb\", hyphenate: false)\n#set par(justify: true)\n\n= Plan\n\nBring a map.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, text).main;
        assert!(
            made.contains(", fill: rgb(\"#fdf6e3\")"),
            "{format:?} {made}"
        );
        assert!(made.contains(", hyphenate: false)"), "{format:?} {made}");
    }
}

#[test]
fn the_sign_of_the_lists_comes_back() {
    // Issue #493.
    for sign in ['–', '▪', '○', '✓', '→'] {
        let rule = format!("#set list(marker: [{sign}])");
        let text = format!("{rule}\n\n- One\n- Two\n  - Three\n\nWords.\n");
        for format in [ExportFormat::Docx, ExportFormat::Latex] {
            let made = by_way_of(&format, &text).main;
            assert!(made.contains(&rule), "{format:?} {made}");
            assert!(
                made.contains("- One\n- Two\n  - Three"),
                "{format:?} {made}"
            );
        }
    }
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, "- One\n- Two\n").main;
        assert!(!made.contains("marker"), "{format:?} {made}");
    }
}

#[test]
fn the_colour_of_the_headings_comes_back() {
    // Issue #486.
    let rule = "#show selector(heading).or(title): set text(fill: rgb(\"#1d5fa8\"))";
    let text = format!("{rule}\n\n#title[Menu]\n\n= Starters\n\nSoup.\n\n== Hot\n\nTea.\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, &text).main.to_lowercase();
        assert!(made.contains(rule), "{format:?} {made}");
        assert!(made.contains("\n= starters\n"), "{format:?} {made}");
    }
}

#[test]
fn room_to_write_in_the_rows_comes_back() {
    // Issue #487.
    for room in ["(y: 14pt)", "(y: 9pt)"] {
        let text = format!(
            "#table(\n  columns: 2,\n  inset: {room},\n  [Monday], [],\n  [Tuesday], [],\n)\n"
        );
        for format in [ExportFormat::Docx, ExportFormat::Latex] {
            let made = by_way_of(&format, &text).main;
            assert!(
                made.contains(&format!("inset: {room},")),
                "{format:?} {made}"
            );
            assert!(!made.contains("align: horizon"), "{format:?} {made}");
        }
    }
}

#[test]
fn room_for_an_answer_comes_back() {
    let text = "#table(\n  columns: (1fr, 1fr),\n  [Address], [#v(3cm)],\n  [Name], [],\n)\n\n☒ Yes ☐ No\n\nOr ☑ yes";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, text).main;
        for part in [
            "[Address], [#v(3cm)],",
            "[Name], [],",
            "☒ Yes ☐ No",
            "Or ☒ yes",
        ] {
            assert!(made.contains(part), "{format:?} {made}");
        }
    }
}

#[test]
fn places_to_sign_come_back() {
    let all = |all: &[&str]| all.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let words = all(&["Signature", "Name", "Date"]);
    for people in [all(&[]), all(&["For the Owner", "The Hirer", "Witness"])] {
        let table = quoin_source::signing_markup(&people, &words).unwrap();
        let text = format!("= Agreement\n\n{table}\n");
        for format in [ExportFormat::Docx, ExportFormat::Latex] {
            let made = by_way_of(&format, &text).main;
            for part in [
                "stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },",
                "align: left + bottom,",
                "[Signature], []",
            ] {
                assert!(made.contains(part), "{format:?} {made}");
            }
            assert!(!made.contains("columns: 2,"), "{format:?} {made}");
        }
    }
    // A table with a line somewhere else is no place to sign.
    let text = "#table(\n  columns: 2,\n  stroke: none,\n  [Tea], [2],\n  table.cell(stroke: (bottom: 0.5pt))[Cake], table.cell(stroke: (bottom: 0.5pt))[3],\n)\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, text).main;
        assert!(!made.contains("calc.odd"), "{format:?} {made}");
    }
}

#[test]
fn a_column_break_comes_back() {
    // Issue #458.
    let text = "#set page(paper: \"a4\", columns: 2)\n\n= Plan\n\nLeft.\n\n#colbreak()\n\nRight.\n\n#colbreak()\n\n#table(\n  columns: 2,\n  [Ada], [4],\n)\n\nUnder.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let made = by_way_of(&format, text).main;
        assert!(
            made.contains("Left.\n\n#colbreak()\n\nRight."),
            "{format:?} {made}"
        );
        assert_eq!(made.matches("#colbreak()").count(), 2, "{format:?} {made}");
    }
}

#[test]
fn a_part_of_the_page_in_columns_still_is() {
    // #501.
    let two = "#columns(2, gutter: 2em)[\n\n== What you need\n\n- Butter\n- Eggs\n\n#colbreak()\n\n- Lemons\n\n]";
    let three = "#columns(3, gutter: 2em)[\n\nOne paragraph only.\n\n]";
    let text = format!("= Cake\n\nFor eight.\n\n{two}\n\nThen bake it.\n\n{three}\n");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        // Among others, all there is, and one after another. LaTeX has the
        // first heading as the highest.
        let alone = two.replace("== ", "= ");
        for text in [
            text.clone(),
            format!("{alone}\n"),
            format!("{alone}\n\n{three}\n"),
        ] {
            let imported = by_way_of(&format, &text);
            assert!(
                imported.main.ends_with(&text),
                "{format:?}\n{}",
                imported.main
            );
            assert!(imported.main.contains(quoin_source::EVEN_COLUMNS));
        }
    }
}

#[test]
fn words_of_another_language_are_still_of_it() {
    let text = "= The #text(lang: \"cy\")[bara brith] of the coast\n\nA #text(lang: \"cy\")[hiraeth _am_ adref], the #text(lang: \"fr\")[#text(fill: rgb(\"#b00020\"))[plat du jour]] and a #text(lang: \"la\")[Parus major] in a line that is longer than all of those together, as most are.\n\nThe Greek #text(lang: \"el\")[λόγος] is a word, and most of this is in English.";
    // Typst takes the first language there is for the document's.
    let own = format!("#set text(lang: \"en\", region: \"GB\")\n\n{text}");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let back = words(&by_way_of(&format, &own));
        assert_eq!(back, text, "{format:?}");
    }
}

#[test]
fn larger_and_smaller_words_keep_their_size() {
    let text = "= Rain #text(size: 1.5em)[now]\n\nA #text(size: 2em)[large *and bold*,] #text(size: 0.65em)[small] word in a line that is as large as the others.\n\n#align(center)[#text(size: 3em)[Ada Lovelace]]\n\n#text(size: 1.25em)[All of a paragraph, which goes on for longer than the rest of them do.]\n\n- #text(fill: rgb(\"#b00020\"))[#text(size: 1.5em)[Red and large]]\n\n#table(\n  columns: (1fr, 1fr),\n  [#text(size: 0.8em)[Small]], [Usual],\n)";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let back = words(&by_way_of(&format, text));
        let back = back.replace("columns: 2", "columns: (1fr, 1fr)");
        assert_eq!(back, text, "{format:?}");
    }
}

#[test]
fn rows_of_pictures_and_a_last_one_come_back() {
    let row = |columns: &str, count: usize| {
        let pictures = "  [#image(\"a.svg\", width: 100%)],\n".repeat(count);
        format!("#grid(\n  columns: ({columns}),\n  gutter: 1em,\n{pictures})")
    };
    let text = format!(
        "Before.\n\n{}\n\n{}\n\nAfter.\n",
        row("2fr, 1fr", 2),
        row("2fr, 1fr", 1)
    );
    let word = words(&there_and_back(&text));
    let shown: Vec<&str> = word.split("\n\n").collect();
    assert_eq!(shown.len(), 4, "{word}");
    for (n, count) in [(1, 2), (2, 1)] {
        assert!(shown[n].starts_with("#grid("), "{word}");
        assert!(shown[n].contains("columns: (2fr, 1fr)"), "{word}");
        assert_eq!(shown[n].matches("image(").count(), count, "{word}");
    }
    let latex = words(&by_way_of(&ExportFormat::Latex, &text));
    let shown: Vec<&str> = latex.split("\n\n").collect();
    assert_eq!(shown.len(), 4, "{latex}");
    assert!(shown[1].starts_with("#grid("), "{latex}");
    assert_eq!(shown[1].matches("image(").count(), 2, "{latex}");
    // LaTeX does not say how many others there would be room for.
    assert!(shown[2].starts_with("#image("), "{latex}");
    assert!(shown[2].contains("width: 65"), "{latex}");
}

#[test]
fn what_comes_after_a_style_comes_back_from_word() {
    // #520.
    let play = "#aside[Fog.]\n\n#who[ROSA]\n\n#speech[It was here.]\n\n#note[Lights.]";
    let text = format!("#import \"/quoin-styles.typ\": aside, note, speech, who\n\n{play}\n");
    let back = there_and_back(&text);
    assert!(back.main.trim_end().ends_with(play), "{}", back.main);
    let own = back.files.iter().find(|(p, _)| p == "quoin-styles.typ");
    let own = String::from_utf8(own.unwrap().1.clone()).unwrap();
    for line in PLAY.lines().chain(NOTE.lines()) {
        assert!(own.contains(&format!("{line}\n")), "{line}\n{own}");
    }
}

#[test]
fn double_lines_stay_double() {
    let source = "#set par(leading: 1.7em, spacing: 2.25em)\n\n= One\n\nThe harbour was quiet when Rosa came down.\n\nNobody answered, though the boat knocked.\n";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let main = by_way_of(&format, source).main;
        assert!(main.contains("leading: 1.7em, spacing: 2.25em"), "{main}");
    }
}

/// Issue #546.
#[test]
fn a_table_in_an_item_of_a_list_stays_in_it() {
    let text = "+ Pick one:\n\n  #table(\n    columns: (1.5fr, 1fr),\n    stroke: none,\n    \
                [Train], [Bus],\n  )\n+ Tell us.\n\nAfter.";
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert_eq!(words(&by_way_of(&format, text)), text, "{format:?}");
    }
}

/// Issue #547.
#[test]
fn lines_to_write_on_in_a_row_are_each_drawn() {
    let line = "#line(length: 100%)";
    let text = format!("Say more:\n\n{line}\n\n{line}\n\n{line}\n\nThank you.");
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        assert_eq!(words(&by_way_of(&format, &text)), text, "{format:?}");
    }
}

/// Issue #547.
#[test]
fn clauses_that_hang_keep_their_numbers_apart_and_their_place() {
    let words = "One\\u{9}two\n\n#hanging-indent[2.1\\u{9}Managers must:]\n\n\
                 #hanging-indent-2[(a)\\u{9}know who is out.]\n\nLast words.";
    let text = format!(
        "#import \"/quoin-styles.typ\": hanging-indent, hanging-indent-2\n#show \"\\t\": h(1.27cm)\n\n{words}\n"
    );
    for format in [ExportFormat::Docx, ExportFormat::Latex] {
        let back = by_way_of(&format, &text);
        assert!(
            back.main.trim_end().ends_with(words),
            "{format:?} {}",
            back.main
        );
        let styles = String::from_utf8_lossy(
            &back
                .files
                .iter()
                .find(|f| f.0.ends_with("quoin-styles.typ"))
                .unwrap()
                .1,
        )
        .into_owned();
        assert!(
            styles.contains("hanging-indent-2(body) = pad(left: 1.27cm, "),
            "{styles}"
        );
    }
}

#[test]
fn a_footnote_marked_twice_is_still_one() {
    let text = "The quay#footnote[Built in 1820.]<built> and the pier#footnote[Later.].\n\nThe quay#footnote(<built>) is older.\n";
    assert_eq!(
        words(&there_and_back(text)),
        "The quay#footnote[Built in 1820.]<note> and the pier#footnote[Later.].\n\nThe quay#footnote(<note>) is older."
    );
}
