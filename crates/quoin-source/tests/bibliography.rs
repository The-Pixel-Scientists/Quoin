//! Adding a bibliography file to the document's `#bibliography(...)` call.

use quoin_source::{Config, Document, Listing, names_file, reads};

fn listed(source: &str) -> Option<String> {
    let mut doc = Document::open(source, Config::default());
    let Listing::Add(patch) = doc.list_bibliography("zotero.bib") else {
        return None;
    };
    let undo = doc.apply_locked(&patch).unwrap();
    let after = doc.source().to_string();
    doc.apply_locked(&undo).unwrap();
    assert_eq!(doc.source(), source);
    Some(after)
}

#[test]
fn a_file_joins_the_bibliography_that_is_there() {
    for (before, after) in [
        (
            "See @a.\n\n#bibliography(\"refs.bib\", style: \"apa\")\n",
            "See @a.\n\n#bibliography((\"refs.bib\", \"/zotero.bib\"), style: \"apa\")\n",
        ),
        (
            "#bibliography((\"a.bib\", \"b.yml\"))\n",
            "#bibliography((\"a.bib\", \"b.yml\", \"/zotero.bib\"))\n",
        ),
        (
            "#bibliography((\"a.bib\",))\n",
            "#bibliography((\"a.bib\", \"/zotero.bib\",))\n",
        ),
        // A comment stays behind what it was behind.
        (
            "#bibliography((\n  \"a.bib\", // mine\n  \"b.bib\" // hers, too\n))\n",
            "#bibliography((\n  \"a.bib\", // mine\n  \"b.bib\", \"/zotero.bib\" // hers, too\n))\n",
        ),
        (
            "#bibliography(( // none yet\n))\n",
            "#bibliography((\"/zotero.bib\", // none yet\n))\n",
        ),
        // A name for a bibliography with its files.
        (
            "#let refs = bibliography.with(\"a.bib\")\n\nText.\n\n#refs(title: none)\n",
            "#let refs = bibliography.with((\"a.bib\", \"/zotero.bib\"))\n\nText.\n\n#refs(title: none)\n",
        ),
        ("#bibliography(())\n", "#bibliography((\"/zotero.bib\",))\n"),
        // Inside code Quoin leaves alone.
        (
            "#show: it => {\n  it\n  bibliography(\"refs.bib\")\n}\n\nText.\n",
            "#show: it => {\n  it\n  bibliography((\"refs.bib\", \"/zotero.bib\"))\n}\n\nText.\n",
        ),
    ] {
        assert_eq!(listed(before).as_deref(), Some(after));
    }
}

#[test]
fn a_document_without_one_gets_it_at_the_end() {
    assert_eq!(
        listed("One idea.").as_deref(),
        Some("One idea.\n\n#bibliography(\"/zotero.bib\")\n")
    );
    assert_eq!(
        listed("One idea.\n").as_deref(),
        Some("One idea.\n\n#bibliography(\"/zotero.bib\")\n")
    );
    // A label or word of that name is not a call.
    assert!(
        listed("The bibliography is below.\n")
            .unwrap()
            .ends_with(")\n")
    );
}

#[test]
fn it_says_whether_the_file_is_listed_or_is_the_persons_to_add() {
    let listing =
        |source: &str| Document::open(source, Config::default()).list_bibliography("zotero.bib");
    for source in [
        "#bibliography(\"zotero.bib\")\n",
        "#bibliography((\"a.bib\", \"/zotero.bib\"))\n",
        "#let files = (\"a.bib\", \"../zotero.bib\")\n#bibliography(files)\n",
    ] {
        assert_eq!(listing(source), Listing::Listed, "{source}");
    }
    for source in [
        "#let files = (\"a.bib\",)\n#bibliography(files)\n",
        "#let files = (\"a.bib\",)\n#bibliography((..files, \"b.bib\"))\n",
        "#bibliography(read(\"a.bib\", encoding: none))\n",
        "#let refs = bibliography.with(style: \"apa\")\n#refs(\"a.bib\")\n",
        "#bibliography(\"a.bib\" + \"\") // \"zotero.bib\"\n",
    ] {
        assert_eq!(listing(source), Listing::ByHand, "{source}");
    }
}

#[test]
fn it_says_what_a_file_reads() {
    let source = "#import \"look.typ\": *\n#import \"@preview/x:1.0.0\"\n#show: page => {\n  page\n  bibliography(\"a.bib\")\n}\n#include \"parts/one.typ\"\n";
    let found = reads(source);
    assert!(found.bibliography);
    assert_eq!(
        found.modules,
        ["look.typ", "@preview/x:1.0.0", "parts/one.typ"]
    );
    assert!(!reads("// #bibliography(\"a.bib\")\nThe bibliography(s).\n").bibliography);
    assert!(names_file(source, "a.bib") && !names_file(source, "one.typ"));
}
