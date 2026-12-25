// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers in a Word document are Word's own, wherever it would come to the
//! same ones, so they keep up with what someone adds there.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// The text, the styles and the numbered lists of the Word file.
fn word(text: &str) -> [String; 3] {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    ["document", "styles", "numbering"].map(|part| {
        let mut text = String::new();
        let mut file = zip.by_name(&format!("word/{part}.xml")).unwrap();
        file.read_to_string(&mut text).unwrap();
        text
    })
}

/// What a reader sees, a paragraph to a line, with the fields as `{..}`.
fn seen(document: &str) -> Vec<String> {
    let tree = roxmltree::Document::parse(document).unwrap();
    let paragraphs = tree.descendants().filter(|n| n.tag_name().name() == "p");
    paragraphs
        .map(|p| {
            let mut out = String::new();
            for n in p.descendants() {
                let what = n.tag_name().name();
                let value = |name: &str| n.attributes().find(|a| a.name() == name);
                match what {
                    "t" => out.push_str(n.text().unwrap_or_default()),
                    "instrText" => {
                        out.push_str(&format!("{{{}|", n.text().unwrap_or_default().trim()));
                    }
                    "fldChar" if value("fldCharType").unwrap().value() == "end" => out.push('}'),
                    "numId" => out.push_str(&format!("[list {}]", value("val").unwrap().value())),
                    _ => {}
                }
            }
            out.replace('\u{a0}', " ")
        })
        .filter(|p| !p.is_empty())
        .collect()
}

#[test]
fn headings_are_numbered_by_their_styles() {
    let text = "#set heading(numbering: \"1.a)\")\n= One <one>\n== Two <two>\n#heading(numbering: none)[Aside]\n= Three\nSee @one, @two and #link(<two>)[there].\n+ First\n";
    let [document, styles, numbering] = word(text);
    assert_eq!(
        seen(&document),
        [
            "One",
            "Two",
            "[list 0]Aside",
            "Three",
            "See Section {REF one \\r \\h|1}, Section {REF two \\r \\h|1.a} and there.",
            "[list 2]First",
        ]
    );
    for (n, form) in [(1, "%1)"), (2, "%1.%2)"), (3, "%1.%2.%3)")] {
        let style = format!("<w:pStyle w:val=\"Heading{n}\"/>");
        let level = numbering.split(&style).nth(1).expect("the level");
        let text = level.split("w:lvlText w:val=\"").nth(1).unwrap();
        assert!(text.starts_with(&format!("{form}\"")), "{n}: {text}");
        let style = styles.split(&format!("w:styleId=\"Heading{n}\"")).nth(1);
        let own = format!(
            "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"1\"/></w:numPr>",
            n - 1
        );
        let style = style.unwrap().split("</w:style>").next().unwrap();
        assert!(style.contains(&own), "{n}: {style}");
    }
}

#[test]
fn a_caption_alone_is_words() {
    let text = "#set figure(numbering: none)\n#figure([a], caption: [Phase 1 of the “*work*”])\n#figure([b], numbering: \"1\", kind: image, supplement: [Phase], caption: [Sea])\n";
    let [document, ..] = word(text);
    let captions = [
        "Phase 1 of the “work”",
        "Phase {SEQ Phase \\* ARABIC|1}: Sea",
    ];
    assert_eq!(seen(&document), ["a", captions[0], "b", captions[1]]);
}

#[test]
fn an_appendix_counts_in_letters() {
    let text = "#set heading(numbering: \"1.1\")\n= One\n#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n= More <more>\n== Still\n\nSee @more.\n";
    let [document, _, numbering] = word(text);
    assert_eq!(
        seen(&document),
        [
            "One",
            "[list 2]More",
            "[list 2]Still",
            "See Appendix {REF more \\r \\h|A}.",
        ]
    );
    assert!(numbering.contains("upperLetter"), "{numbering}");
}

/// Word would write other numbers for these, so the ones of the pages stay.
#[test]
fn what_word_would_count_otherwise_is_written_out() {
    for (text, first) in [
        // Word starts the level that was left out at one.
        (
            "#set heading(numbering: \"1.1\")\n== Deep\n= Next\n",
            "0.1 Deep",
        ),
        (
            "#set heading(numbering: \"1.1\")\n#counter(heading).update(4)\n= Late\n",
            "5 Late",
        ),
        (
            "#set heading(numbering: (..n) => \"No \" + str(n.at(0)))\n= Own\n",
            "No 1 Own",
        ),
        ("#set heading(numbering: \"①\")\n= Ring\n", "① Ring"),
        ("= None\n", "None"),
    ] {
        let [document, styles, _] = word(text);
        assert_eq!(seen(&document)[0], first);
        assert!(!styles.contains("<w:numPr>"), "{text}");
    }
}

#[test]
fn captions_and_their_lists_are_fields() {
    let text = "#outline(title: none, target: figure.where(kind: table))\n\nSee @a, @t and #ref(<b>, supplement: none).\n\n#figure([x], kind: image, supplement: [Figure], caption: [One]) <a>\n\n#figure([y], kind: image, supplement: [Figure], caption: [Two]) <b>\n\n#figure(table[z], caption: [Three]) <t>\n";
    let [document, ..] = word(text);
    let seen = seen(&document);
    assert_eq!(
        seen[..2],
        [
            "{TOC \\h \\z \\c \"Table\"|Table 1: Three{PAGEREF t \\h|1}}",
            "See {REF _Ref_Caption_1 \\h|Figure 1}, {REF _Ref_Caption_3 \\h|Table 1} and {REF _Ref_Number_2 \\h|2}.",
        ]
    );
    for caption in [
        "Figure {SEQ Figure \\* ARABIC|1}: One",
        "Figure {SEQ Figure \\* ARABIC|2}: Two",
        "Table {SEQ Table \\* ARABIC|1}: Three",
    ] {
        assert!(seen.iter().any(|p| p == caption), "{caption}: {seen:#?}");
    }
}

#[test]
fn a_figure_with_no_caption_counts() {
    let text = "#outline(title: none, target: figure.where(kind: image))\n\n#figure([x], kind: image, supplement: [Figure], caption: [One])\n\n#figure([y], kind: image, supplement: [Figure])\n\n#figure([z], kind: image, supplement: [Figure], caption: [Three])\n";
    let [document, ..] = word(text);
    let seen = seen(&document);
    assert!(
        seen[0].starts_with("{TOC \\h \\z \\c \"Figure\"|"),
        "{seen:#?}"
    );
    let caption = "{SEQ Figure \\h|}Figure {SEQ Figure \\* ARABIC|3}: Three";
    assert!(seen.iter().any(|p| p == caption), "{seen:#?}");
}

/// Figures that start again, or count within a chapter.
#[test]
fn captions_that_word_would_count_otherwise_are_written_out() {
    let text = "#figure([x], supplement: [Figure], kind: image, caption: [One])\n\n#counter(figure.where(kind: image)).update(4)\n#figure([y], supplement: [Figure], kind: image, caption: [Five]) <five>\n\n#figure(table[z], numbering: n => \"2.\" + str(n), caption: [Three])\n\nSee @five.\n";
    let [document, ..] = word(text);
    assert!(!document.contains("SEQ "), "{document}");
    let seen = seen(&document);
    for words in [
        "Figure 1: One",
        "Figure 5: Five",
        "Table 2.1: Three",
        "See Figure 5.",
    ] {
        assert!(seen.iter().any(|p| p == words), "{words}: {seen:#?}");
    }
}
