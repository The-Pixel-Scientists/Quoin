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

/// Issue #215.
#[test]
fn references_get_the_rule_they_need_once() {
    let ready = |src: &str, kind: &str| {
        let mut doc = open(src);
        doc.ready_references(kind).map(|patch| {
            doc.apply_locked(&patch).unwrap();
            assert_eq!(doc.ready_references(kind), None, "{}", doc.source());
            doc.source().to_string()
        })
    };
    let made = ready("#set text(size: 12pt)\n\n= Tides <tides>\n", "heading").unwrap();
    let (before, after) = made.split_once("#show ref: ").unwrap();
    assert_eq!(before, "#set text(size: 12pt)\n");
    assert!(after.ends_with("\n\n= Tides <tides>\n"), "{after}");
    assert_eq!(
        ready("$ x $ <eq>\n", "equation").unwrap(),
        "#set math.equation(numbering: \"(1)\")\n\n$ x $ <eq>\n"
    );
    for (src, kind) in [
        ("#set heading(numbering: \"1.1\")\n\n= A\n", "heading"),
        ("#show ref: strong\n\n= A\n", "heading"),
        (
            "#set math.equation(numbering: \"(A)\")\n\n$ x $\n",
            "equation",
        ),
        ("= A\n", "figure"),
    ] {
        assert_eq!(ready(src, kind), None, "{src}");
    }
    // A function can leave a heading out, and `none` leaves them all out.
    for numbering in ["(..n) => numbering(\"1\", ..n)", "none"] {
        let src = format!("#set heading(numbering: {numbering})\n\n= A\n");
        assert!(ready(&src, "heading").is_some(), "{src}");
    }
}

#[test]
fn headings_are_numbered_for_the_whole_document() {
    let mut doc = open("#set text(size: 12pt)\n\n= A\n");
    assert_eq!(doc.doc_settings().headings, None);
    let patch = doc.set_doc_setting("heading", "numbering", Some("\"1.1\""));
    doc.apply_locked(&patch.unwrap()).unwrap();
    assert_eq!(
        doc.source(),
        "#set text(size: 12pt)\n#set heading(numbering: \"1.1\")\n\n= A\n"
    );
    assert_eq!(doc.doc_settings().headings.as_deref(), Some("\"1.1\""));
}
