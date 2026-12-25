// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document that goes out to Word and comes back in is still the document.

mod common;

use common::{Folder, check};
use quoin_compile::{Compiler, ExportFormat, Location};
use quoin_import::{Imported, import};

const WORKS: &str = "@book{vale2019,\n  author = {Vale, Rosa and Okoro, Ngozi},\n  title = {Tides},\n  publisher = {Quay Press},\n  year = {2019},\n}\n@article{love:1843,\n  author = {Lovelace, Ada},\n  title = {A Sketch},\n  journal = {Memoirs},\n  volume = {3},\n  pages = {666--731},\n  date = {1843},\n  doi = {10.1000/xyz},\n}\n";

fn there_and_back(text: &str) -> Imported {
    let folder = Folder::new();
    folder.write("main.typ", text.as_bytes());
    folder.write("works.bib", WORKS.as_bytes());
    let place = Location::find(&folder.path("main.typ")).unwrap();
    let mut document = Compiler::open(&place).unwrap();
    document.compile(&Default::default());
    let word = document.export(&ExportFormat::Docx).unwrap().remove(0);
    folder.write("report.docx", &word);
    let imported = import(&folder.path("report.docx")).unwrap();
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
    let text = "#set heading(numbering: \"1.1\")\n\n#outline(title: [Every table], target: figure.where(kind: table))\n\n#outline(title: none, target: figure.where(kind: table))\n\n#outline()\n\n= One <one>\n\nSee @one, @under, @more, @boats and #ref(<boats>, supplement: none).\n\n== Under <under>\n\n#figure(\n  table(columns: 2, [a], [b]),\n  caption: [Boats],\n) <boats>\n\nWords.\n\n#figure(table[a], caption: [Two])\n\n#heading(numbering: none)[Aside]\n\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n= More <more>\n";
    let imported = there_and_back(text);
    assert!(imported.main.contains("#set heading(numbering: \"1.1\")"));
    assert_eq!(
        words(&imported),
        "#outline(title: [Every table], target: figure.where(kind: table))\n\n#outline(title: none, target: figure.where(kind: table))\n\n#outline()\n\n= One <one>\n\nSee #ref(<one>), #ref(<under>), #ref(<more>), #ref(<fig-boats>) and #ref(<fig-boats>, supplement: none).\n\n== Under <under>\n\n#figure(\n  table(\n    columns: (1fr, 1fr),\n    [a], [b],\n  ),\n  caption: [Boats],\n) <fig-boats>\n\nWords.\n\n#figure(\n  table(\n    columns: (1fr,),\n    [a],\n  ),\n  caption: [Two],\n)\n\n#heading(level: 1, numbering: none)[Aside]\n\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n= More <more>"
    );
}
