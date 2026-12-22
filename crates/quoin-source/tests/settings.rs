use quoin_source::{Config, Document};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn settings_read_and_change_as_a_form() {
    // #124.
    let src = "#set document(title: \"Untitled\")\n#set page(paper: \"a4\")\n#set text(lang: \"en\", region: \"gb\")\n\n= Untitled\n";
    let mut doc = open(src);
    let s = doc.doc_settings();
    assert_eq!(s.title.as_deref(), Some("Untitled"));
    assert_eq!(s.paper.as_deref(), Some("a4"));
    assert_eq!(s.lang.as_deref(), Some("en"));
    assert_eq!(s.region.as_deref(), Some("gb"));
    assert_eq!(s.size, None);

    let p = doc
        .set_doc_setting("page", "paper", Some("\"us-letter\""))
        .unwrap();
    doc.apply_locked(&p).unwrap();
    assert!(doc.source().contains("#set page(paper: \"us-letter\")"));
    let p = doc.set_doc_setting("text", "size", Some("12pt")).unwrap();
    doc.apply_locked(&p).unwrap();
    assert!(
        doc.source()
            .contains("#set text(lang: \"en\", region: \"gb\", size: 12pt)"),
        "{}",
        doc.source()
    );
    let p = doc
        .set_doc_setting("document", "author", Some(&quoin_source::quote("A \"B\"")))
        .unwrap();
    doc.apply_locked(&p).unwrap();
    assert_eq!(doc.doc_settings().author.as_deref(), Some("A \"B\""));
    let p = doc.set_doc_setting("text", "region", None).unwrap();
    doc.apply_locked(&p).unwrap();
    assert!(
        doc.source().contains("#set text(lang: \"en\", size: 12pt)"),
        "{}",
        doc.source()
    );
    let p = doc.set_doc_setting("text", "size", None).unwrap();
    doc.apply_locked(&p).unwrap();
    assert!(
        doc.source().contains("#set text(lang: \"en\")"),
        "{}",
        doc.source()
    );
    assert_eq!(doc.error_count(), 0);

    // A rule that is not there yet goes after the others.
    let mut doc = open("#set page(paper: \"a4\")\n\nHello.\n");
    let p = doc
        .set_doc_setting("document", "title", Some("\"Hi\""))
        .unwrap();
    doc.apply_locked(&p).unwrap();
    assert_eq!(
        doc.source(),
        "#set page(paper: \"a4\")\n#set document(title: \"Hi\")\n\nHello.\n"
    );
    let mut doc = open("Hello.\n");
    let p = doc.set_doc_setting("text", "lang", Some("\"cy\"")).unwrap();
    doc.apply_locked(&p).unwrap();
    assert_eq!(doc.source(), "#set text(lang: \"cy\")\n\nHello.\n");
    // Only the form's own settings, and only whole values.
    assert!(doc.set_doc_setting("page", "fill", Some("red")).is_err());
    assert!(
        doc.set_doc_setting("text", "size", Some("12pt) #evil("))
            .is_err()
    );
}
