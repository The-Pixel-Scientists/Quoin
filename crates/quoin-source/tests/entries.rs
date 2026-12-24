//! Words marked for the index and the glossary, and the two lists (#307).

use quoin_source::{Config, Document, EditError, Entry, Listed, Patch};

fn index(word: &str, under: Option<&str>) -> Entry {
    Entry::Index {
        word: word.into(),
        under: under.map(Into::into),
    }
}

fn glossary(word: &str, meaning: &str) -> Entry {
    Entry::Glossary {
        word: word.into(),
        meaning: meaning.into(),
    }
}

fn open(source: &str) -> Document {
    Document::open(source, Config::default())
}

fn after(source: &str, patch: Patch) -> String {
    let mut doc = open(source);
    doc.apply(&patch).unwrap();
    doc.source().to_string()
}

#[test]
fn a_mark_goes_after_its_words_and_reads_back() {
    let source = "The harbour (north) is dry.\n";
    let doc = open(source);
    let at = source.find(" (north)").unwrap();
    for (entry, call) in [
        (index("harbour", None), "#index-mark(\"harbour\");"),
        (
            index("a \"north\" wall", Some("harbour")),
            "#index-mark(\"a \\\"north\\\" wall\", under: \"harbour\");",
        ),
        (
            glossary("WRP", "World *Risk* Poll, #1 \u{2013} \"so\"\nto say"),
            "#glossary-mark(\"WRP\", [World \\*Risk\\* Poll, \\#1 \u{2013} \"so\" to say]);",
        ),
    ] {
        // Right before a bracket, which the call would take for its own.
        let made = after("The harbour(north).\n", {
            open("The harbour(north).\n")
                .insert_entry(11, &entry)
                .unwrap()
        });
        assert_eq!(made, format!("The harbour{call}(north).\n"));
        let made = after(source, doc.insert_entry(at, &entry).unwrap());
        let read = open(&made).entries();
        let same = match entry.clone() {
            Entry::Glossary { word, meaning } => glossary(&word, &meaning.replace('\n', " ")),
            other => other,
        };
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].entry.as_ref(), Some(&same), "{made}");
    }
    for empty in [index(" ", None), glossary("WRP", " ")] {
        assert!(doc.insert_entry(at, &empty).is_err());
    }
}

#[test]
fn a_mark_is_changed_unless_it_was_written_by_hand() {
    let source = "= A wall#index-mark(\"wall\")\n\nAn #emph[AIS#glossary-mark(\"AIS\")[What a *ship* says]].\n";
    let read = open(source).entries();
    assert_eq!(read[0].entry, Some(index("wall", None)));
    // The window would lose the bold.
    assert_eq!(read[1].entry, None);
    let patch = open(source)
        .set_entry(read[0].range.clone(), &index("walls", Some("harbour")))
        .unwrap();
    assert!(
        after(source, patch).starts_with("= A wall#index-mark(\"walls\", under: \"harbour\")\n")
    );
    let wrong = open(source).set_entry(0..4, &index("walls", None));
    assert!(matches!(
        wrong,
        Err(EditError::Locked | EditError::WrongKind)
    ));
}

#[test]
fn the_lists_are_pieces_of_their_own() {
    let source = "One.\n\nTwo.\n";
    let doc = open(source);
    let (patch, _) = doc
        .insert_contents(
            source.len(),
            Some(Listed::Index),
            Some("Index of ships"),
            Some(2),
        )
        .unwrap();
    let made = after(source, patch);
    assert!(
        made.contains("\n\n#index-list(title: [Index of ships])"),
        "{made}"
    );
    let made = made.replace("ships])", "ships], columns: 3)");
    let doc = open(&made);
    let block = (doc.blocks().iter())
        .position(|b| made[b.range.clone()].starts_with("#index-list"))
        .unwrap();
    let patch = doc.set_contents(block, None, Some(""), None).unwrap();
    assert!(after(&made, patch).contains("#index-list(title: none, columns: 3)"));
    assert!(
        doc.set_contents(block, Some(Listed::Headings), None, None)
            .is_err()
    );
    let (patch, _) = doc.remove_piece(block).unwrap();
    assert!(!after(&made, patch).contains("index-list"));

    let import = doc.import_index(&["index-list"]).unwrap();
    let mut doc = open(&made);
    doc.apply_locked(&import).unwrap();
    assert!(
        doc.source()
            .starts_with("#import \"/quoin-index.typ\": index-list\n")
    );
    let more = doc.import_index(&["index-mark"]).unwrap();
    doc.apply_locked(&more).unwrap();
    assert!(
        doc.source()
            .starts_with("#import \"/quoin-index.typ\": index-list, index-mark\n")
    );
    assert!(doc.import_index(&["index-mark"]).is_none());
}
