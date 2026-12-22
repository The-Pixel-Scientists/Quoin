//! Adding a bibliography file to the document's `#bibliography(...)` call.

use quoin_source::{Config, Document};

fn listed(source: &str) -> Option<String> {
    let mut doc = Document::open(source, Config::default());
    let patch = doc.list_bibliography("zotero.bib")?;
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
            "#bibliography((\"a.bib\", \"/zotero.bib\"))\n",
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
fn nothing_changes_where_it_is_listed_or_cannot_be_followed() {
    for source in [
        "#bibliography(\"zotero.bib\")\n",
        "#bibliography((\"a.bib\", \"/zotero.bib\"))\n",
        "#let files = (\"a.bib\",)\n#bibliography(files)\n",
    ] {
        assert_eq!(listed(source), None, "{source}");
    }
}
