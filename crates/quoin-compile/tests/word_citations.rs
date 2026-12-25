// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations in a Word document are fields that Zotero can work with.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const WORKS: &str = "@book{tides,\n  author = {van der Vale, Rosa and {Quay & Co}},\n  title = {Tides},\n  year = {2019},\n}\n@report{bars,\n  author = {Okoro, Ngozi},\n  title = {Bars},\n  institution = {Port},\n  number = {7},\n  date = {2020-03-02},\n}\n";

/// The parts of the Word file that `text` makes. One it lacks is empty.
fn made<const N: usize>(text: &str, parts: [&str; N]) -> [String; N] {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    std::fs::write(folder.path().join("works.bib"), WORKS).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    parts.map(|part| {
        let mut text = String::new();
        if let Ok(mut file) = zip.by_name(part) {
            file.read_to_string(&mut text).unwrap();
        }
        text
    })
}

/// What Zotero reads in each citation.
fn citations(document: &str) -> Vec<serde_json::Value> {
    let start = "ADDIN ZOTERO_ITEM CSL_CITATION ";
    (document.split(start).skip(1))
        .map(|rest| {
            let said = rest.split("</w:instrText>").next().unwrap();
            let said = said.replace("&quot;", "\"").replace("&amp;", "&");
            serde_json::from_str(&said).unwrap()
        })
        .collect()
}

#[test]
fn each_holds_its_works_and_place() {
    let text = "Known @tides[pp. 3--5] @bars. As #cite(<bars>, form: \"prose\") say.#footnote[See @tides.]\n\n#bibliography(\"works.bib\", style: \"apa\")\n";
    let [document, notes, custom, rels, types] = made(
        text,
        [
            "word/document.xml",
            "word/footnotes.xml",
            "docProps/custom.xml",
            "_rels/.rels",
            "[Content_Types].xml",
        ],
    );
    let found = citations(&document);
    assert_eq!(found.len(), 2, "{document}");
    let both = &found[0]["citationItems"];
    assert_eq!(both.as_array().unwrap().len(), 2);
    assert_eq!(both[0]["locator"], "3\u{2013}5");
    assert_eq!(both[0]["label"], "page");
    let tides = &both[0]["itemData"];
    assert_eq!(tides["type"], "book");
    assert_eq!(tides["citation-key"], "tides");
    assert_eq!(tides["author"][0]["family"], "Vale");
    assert_eq!(tides["author"][0]["non-dropping-particle"], "van der");
    assert_eq!(tides["author"][1]["literal"], "Quay & Co");
    let bars = &both[1]["itemData"];
    assert_eq!(bars["type"], "report");
    assert_eq!(bars["number"], "7");
    assert_eq!(bars["publisher"], "Port");
    assert_eq!(
        bars["issued"]["date-parts"][0],
        serde_json::json!([2020, 3, 2])
    );
    assert!(found[0]["properties"]["dontUpdate"].is_null());

    // Zotero has no name for this one, so it leaves the words be.
    assert_eq!(found[1]["properties"]["dontUpdate"], true);
    assert_eq!(found[1]["properties"]["plainCitation"], "Okoro (2020)");

    // A work has the same name wherever it is cited.
    let noted = citations(&notes);
    assert_eq!(noted[0]["citationItems"][0]["uris"], both[0]["uris"]);

    // The list is one field, which starts and ends in its paragraphs.
    assert_eq!(document.matches("ADDIN ZOTERO_BIBL ").count(), 1);
    let (begun, ended) = (
        document.matches("\"begin\"").count(),
        document.matches("\"end\"").count(),
    );
    assert_eq!((begun, ended), (3, 3), "{document}");
    assert!(custom.contains("ZOTERO_PREF_1"));
    assert!(custom.contains("/styles/apa"), "{custom}");
    assert!(rels.contains("docProps/custom.xml"));
    assert!(types.contains("/docProps/custom.xml"));
}

/// The words stay as they are, and Zotero still knows that the work is
/// cited, so it stays in the list.
#[test]
fn a_year_on_its_own_still_cites_its_work() {
    let text = "Vale says so (#cite(<tides>, form: \"year\")), and @bars[2nd edition] too.\n\n#bibliography(\"works.bib\", style: \"apa\")\n";
    let [document] = made(text, ["word/document.xml"]);
    let found = citations(&document);
    assert_eq!(found[0]["properties"]["plainCitation"], "2019");
    assert_eq!(found[0]["properties"]["dontUpdate"], true);
    let edition = &found[1]["citationItems"][0];
    assert_eq!(edition["suffix"], ", 2nd edition");
    assert!(edition["locator"].is_null());
}

/// Zotero would write these otherwise, or has nothing like them.
#[test]
fn what_zotero_would_change_stays_words() {
    for text in [
        "@tides\n\n#bibliography(\"works.bib\", style: \"chicago-notes\")\n",
        "@tides\n\n#bibliography(\"works.bib\", full: true)\n",
        "@tides and #cite(<bars>, form: none)\n\n#bibliography(\"works.bib\")\n",
        "@bars and #cite(<tides>, style: \"apa\")\n\n#bibliography(\"works.bib\")\n",
        "Nothing is cited.\n",
    ] {
        let [document, custom] = made(text, ["word/document.xml", "docProps/custom.xml"]);
        assert!(!document.contains("ZOTERO"), "{text}{document}");
        assert_eq!(custom, "", "{text}");
    }
}

#[test]
fn a_list_of_figures_cites_nothing_again() {
    let text = "#outline(target: figure)\n\n#figure(rect(), caption: [A quay, from @tides])\n\n#bibliography(\"works.bib\")\n";
    let [document] = made(text, ["word/document.xml"]);
    assert_eq!(citations(&document).len(), 1, "{document}");
}

#[test]
fn only_web_addresses_look_like_links() {
    let text = "#set heading(numbering: \"1\")\n= One <one>\n\nSee @one, @tides and #link(\"https://example.org\")[this].\n\n#bibliography(\"works.bib\")\n";
    let [document] = made(text, ["word/document.xml"]);
    assert_eq!(document.matches("\"Hyperlink\"").count(), 1, "{document}");
    assert!(document.contains("<w:hyperlink w:anchor="), "{document}");
}

#[test]
fn a_line_among_words_is_a_blank_to_fill_in() {
    let text = "Name: #box(line(length: 4cm)) Date: #box(line(length: 2cm)) today.\n\n#line(length: 100%)\n\n#table(line(length: 2cm))\n";
    let [document] = made(text, ["word/document.xml"]);
    let words = format!("Name: {} Date: {} today.", "_".repeat(21), "_".repeat(10));
    assert!(document.contains(&words), "{document}");
    assert_eq!(document.matches("\"Rule\"").count(), 2, "{document}");
}

#[test]
fn the_file_says_who_wrote_it_and_what_about() {
    let text = "#set document(title: \"A & B\", author: (\"Ann\", \"Bo\"), keywords: (\"sea\", \"tide\"), description: \"On tides\")\nIn #smallcaps[small] letters.\n\n#line(length: 100%)\n";
    let [core, document] = made(text, ["docProps/core.xml", "word/document.xml"]);
    for part in [
        "<dc:title>A &amp; B</dc:title>",
        "<dc:creator>Ann; Bo</dc:creator>",
        "<cp:keywords>sea, tide</cp:keywords>",
        "<dc:description>On tides</dc:description>",
    ] {
        assert!(core.contains(part), "{part}: {core}");
    }
    assert!(document.contains("<w:smallCaps/>"), "{document}");
    assert!(document.contains("\"Rule\""), "{document}");
}
