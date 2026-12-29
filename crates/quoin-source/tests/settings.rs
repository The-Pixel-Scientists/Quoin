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
    assert!(doc.set_doc_setting("page", "bleed", Some("3mm")).is_err());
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
        (
            "#set math.equation(numbering: \"(A)\")\n\n$ x $\n",
            "equation",
        ),
        ("= A\n", "figure"),
    ] {
        assert_eq!(ready(src, kind), None, "{src}");
    }
    // Neither says that every heading has a number, and a later part may
    // take them away.
    for rule in ["set heading(numbering: \"1.1\")", "show ref: strong"] {
        let src = format!("#{rule}\n\n= A\n");
        assert!(ready(&src, "heading").is_some(), "{src}");
    }
    assert_eq!(
        ready("#set math.equation(numbering: none)\n\n$ x $\n", "equation").unwrap(),
        "#set math.equation(numbering: \"(1)\")\n\n$ x $\n"
    );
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
    // An appendix with letters keeps them.
    let appendix = "#set heading(numbering: \"A.1\")\n\n= Tables\n";
    let mut doc = open(&format!("= A\n\n{appendix}"));
    assert_eq!(doc.doc_settings().headings, None);
    assert!(doc.set_doc_setting("heading", "numbering", None).is_err());
    let patch = doc.set_doc_setting("heading", "numbering", Some("\"1\""));
    doc.apply_locked(&patch.unwrap()).unwrap();
    let made = doc.source();
    assert!(
        made.starts_with("#set heading(numbering: \"1\")\n\n= A"),
        "{made}"
    );
    assert!(made.ends_with(appendix), "{made}");
}

#[test]
fn fonts_and_spacing_are_set_for_the_whole_document() {
    // Issue #275.
    let mut doc = open("#set text(lang: \"en\")\n\nWords.\n\n#set text(font: \"Mono\")\nCode.\n");
    assert_eq!(doc.doc_settings().font, None, "that is for a part");
    for (rule, name, value) in [
        ("text", "font", "\"Georgia\""),
        ("heading text", "font", "\"Source Sans 3\""),
        ("heading text", "fill", "rgb(\"#1d5fa8\")"),
        ("par", "leading", "1.1em"),
        ("par", "spacing", "1.65em"),
        ("par", "first-line-indent", "1.5em"),
        ("par", "justify", "true"),
        ("text", "hyphenate", "false"),
        ("page", "fill", "rgb(\"#fdf6e3\")"),
    ] {
        let p = doc.set_doc_setting(rule, name, Some(value)).unwrap();
        doc.apply_locked(&p).unwrap();
    }
    assert_eq!(
        doc.source(),
        "#set text(lang: \"en\", font: \"Georgia\", hyphenate: false)\n#show selector(heading).or(title): set text(font: \"Source Sans 3\", fill: rgb(\"#1d5fa8\"))\n#set par(leading: 1.1em, spacing: 1.65em, first-line-indent: 1.5em, justify: true)\n#set page(fill: rgb(\"#fdf6e3\"))\n\nWords.\n\n#set text(font: \"Mono\")\nCode.\n"
    );
    let s = doc.doc_settings();
    let all = [
        s.font,
        s.heading_font,
        s.heading_fill,
        s.leading,
        s.spacing,
        s.indent,
        s.justify,
        s.hyphenate,
        s.fill,
    ];
    let all: Vec<_> = all.iter().flatten().map(String::as_str).collect();
    assert_eq!(
        all,
        [
            "Georgia",
            "Source Sans 3",
            "rgb(\"#1d5fa8\")",
            "1.1em",
            "1.65em",
            "1.5em",
            "true",
            "false",
            "rgb(\"#fdf6e3\")"
        ]
    );
    let p = doc.set_doc_setting("heading text", "font", None).unwrap();
    doc.apply_locked(&p).unwrap();
    assert_eq!(doc.doc_settings().heading_font, None);
    assert_eq!(doc.error_count(), 0);

    // Where `title` is a name of the document's own, the rule leaves it out.
    for own in [
        "#let title = \"Annual report\"\n#set document(title: title)\n",
        "#import \"@preview/thing:1.0.0\": *\n",
        "#import \"names.typ\": title\n",
    ] {
        let mut doc = open(&format!("{own}\n= A\n"));
        let p = doc.set_doc_setting("heading text", "font", Some("\"Lato\""));
        doc.apply_locked(&p.unwrap()).unwrap();
        assert!(
            doc.source()
                .contains("#show heading: set text(font: \"Lato\")\n"),
            "{}",
            doc.source()
        );
    }

    // One that leaves the title out is read and changed as it is.
    let mut doc = open("#show heading: set text(font: \"Lato\")\n\n= A\n");
    assert_eq!(doc.doc_settings().heading_font.as_deref(), Some("Lato"));
    let p = doc.set_doc_setting("heading text", "font", Some("\"Inter\""));
    doc.apply_locked(&p.unwrap()).unwrap();
    assert!(
        doc.source()
            .starts_with("#show heading: set text(font: \"Inter\")\n")
    );

    // A list gives its first, and other Typst is said to be there.
    let font = |src: &str| {
        let s = open(src).doc_settings();
        (s.font, s.font_by_hand)
    };
    let list = "#set text(font: (\"Lato\", \"Arial\"))\n";
    assert_eq!(font(list), (Some("Lato".into()), false));
    for by_hand in ["brand", "(name: \"Lato\")", "(brand, \"Lato\")"] {
        let src = format!("#set text(font: {by_hand})\n");
        assert_eq!(font(&src), (None, true), "{by_hand}");
    }
    // Rules for headings that do more than set their text are not read.
    let src = "#show heading: it => it\n#show heading.where(level: 1): set text(font: \"A\")\n";
    assert_eq!(open(src).doc_settings().heading_font, None);
}

#[test]
fn main_headings_can_each_start_a_page() {
    let before = "#set text(lang: \"en\")\n\n= One\n\nWords.\n";
    let set = |text: &str, value: Option<&str>| {
        let mut d = Document::open(text, Config::default());
        let patch = d.set_doc_setting("chapters", "start a page", value)?;
        d.apply_locked(&patch).unwrap();
        Ok::<_, quoin_source::EditError>((d.source().to_string(), d.doc_settings().chapters))
    };
    let (after, on) = set(before, Some("true")).unwrap();
    assert_eq!(on.as_deref(), Some("true"));
    assert_eq!(
        after,
        format!(
            "#set text(lang: \"en\")\n{}\n= One\n\nWords.\n",
            quoin_source::CHAPTERS
        )
    );
    assert_eq!(set(&after, None).unwrap(), (before.to_string(), None));
    // On the right of an open book (#445).
    let (right, on) = set(&after, Some("right")).unwrap();
    assert_eq!(on.as_deref(), Some("right"));
    let rules = [quoin_source::CHAPTERS, quoin_source::CHAPTERS_RIGHT];
    assert_eq!(right, after.replace(rules[0], rules[1]));
    assert_eq!(set(&right, Some("true")).unwrap().0, after);
    assert!(set(&right, Some("left")).is_err());
    assert!(set(before, None).is_err() && set(&after, Some("true")).is_err());
}

#[test]
fn main_headings_can_have_a_line_under_them() {
    let before = "#set text(lang: \"en\")\n\n= One\n\nWords.\n";
    let set = |text: &str, value: Option<&str>| {
        let mut d = Document::open(text, Config::default());
        let patch = d.set_doc_setting("heading", "line under", value)?;
        d.apply_locked(&patch).unwrap();
        Ok::<_, quoin_source::EditError>((d.source().to_string(), d.doc_settings().ruled))
    };
    let (after, on) = set(before, Some("true")).unwrap();
    assert!(on && after.contains(&format!("\n{}\n= One", quoin_source::HEADING_LINES)));
    assert_eq!(set(&after, None).unwrap(), (before.to_string(), false));
    assert!(set(before, None).is_err() && set(&after, Some("true")).is_err());
}

#[test]
fn the_captions_of_tables_can_be_above_them() {
    let before = "#set text(lang: \"en\")\n\n= One\n\nWords.\n";
    let set = |text: &str, value: Option<&str>| {
        let mut d = Document::open(text, Config::default());
        let patch = d.set_doc_setting("table", "captions above", value)?;
        d.apply_locked(&patch).unwrap();
        let on = d.doc_settings().captions_above;
        Ok::<_, quoin_source::EditError>((d.source().to_string(), on))
    };
    let (after, on) = set(before, Some("true")).unwrap();
    assert!(on && after.contains(&format!("\n{}\n= One", quoin_source::CAPTIONS_ABOVE)));
    assert_eq!(set(&after, None).unwrap(), (before.to_string(), false));
    assert!(set(before, None).is_err() && set(&after, Some("true")).is_err());
}

/// The title stands in the middle by a rule of its own (#430).
#[test]
fn the_title_can_stand_in_the_middle() {
    let before = "#set text(lang: \"en\")\n\n#title[Menu]\n\nWords.\n";
    let set = |text: &str, side: Option<&str>| {
        let mut d = Document::open(text, Config::default());
        let patch = d.set_doc_setting("title", "align", side)?;
        d.apply_locked(&patch).unwrap();
        Ok::<_, quoin_source::EditError>((d.source().to_string(), d.doc_settings().title_side))
    };
    let (middle, side) = set(before, Some("center")).unwrap();
    assert_eq!(
        middle,
        "#set text(lang: \"en\")\n#show title: set align(center)\n\n#title[Menu]\n\nWords.\n"
    );
    assert_eq!(side.as_deref(), Some("center"));
    let (right, side) = set(&middle, Some("right")).unwrap();
    assert_eq!(right, middle.replace("center", "right"));
    assert_eq!(side.as_deref(), Some("right"));
    assert_eq!(set(&right, None).unwrap(), (before.to_string(), None));
    assert!(set(before, Some("center); x")).is_err());
    // An `#align` round it would hide it from the writing.
    let doc = Document::open(before, Config::default());
    let title = doc
        .blocks()
        .iter()
        .position(|b| b.range.start == before.find("#title").unwrap());
    let title = title.unwrap();
    let round = doc.set_side(title, title, Some(quoin_source::Across::Centre), 0);
    assert!(round.is_err());
}

/// So do the headings of a level, all of them (#438).
#[test]
fn the_headings_of_a_level_stand_together() {
    let mut d = Document::open(
        "#set text(lang: \"en\")\n\n= One\n\n== Two\n",
        Config::default(),
    );
    let mut set = |name: &str, side: Option<&str>| {
        let patch = d.set_doc_setting("heading", name, side)?;
        d.apply_locked(&patch).unwrap();
        let sides = d
            .doc_settings()
            .heading_sides
            .into_iter()
            .collect::<Vec<_>>();
        Ok::<_, quoin_source::EditError>((d.source().to_string(), sides))
    };
    let (text, sides) = set("align 2", Some("center")).unwrap();
    assert_eq!(
        text,
        "#set text(lang: \"en\")\n#show heading.where(level: 2): set align(center)\n\n= One\n\n== Two\n"
    );
    assert_eq!(sides, [(2, "center".to_string())]);
    let (_, sides) = set("align 1", Some("right")).unwrap();
    assert_eq!(sides, [(1, "right".into()), (2, "center".into())]);
    set("align 1", None).unwrap();
    assert_eq!(
        set("align 2", None).unwrap(),
        (
            "#set text(lang: \"en\")\n\n= One\n\n== Two\n".into(),
            vec![]
        )
    );
    assert!(set("align 7", Some("center")).is_err());
    assert!(set("align 1", Some("top")).is_err());
}

#[test]
fn a_label_is_a_width_and_a_height() {
    // #450.
    let set = |doc: &mut Document, value: Option<&str>| {
        let patch = doc.set_doc_setting("page", "paper", value).unwrap();
        doc.apply_locked(&patch).unwrap();
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        doc.source().to_string()
    };
    let mut doc = open("#set page(paper: \"a4\", margin: 1cm)\n\nAnn Jones\n");
    assert_eq!(
        set(&mut doc, Some("(63.5mm, 38.1mm)")),
        "#set page(margin: 1cm, width: 63.5mm, height: 38.1mm)\n\nAnn Jones\n"
    );
    assert_eq!(
        doc.doc_settings().paper.as_deref(),
        Some("(63.5mm, 38.1mm)")
    );
    assert_eq!(
        set(&mut doc, Some("(4in, 2in)")),
        "#set page(margin: 1cm, width: 4in, height: 2in)\n\nAnn Jones\n"
    );
    assert_eq!(
        set(&mut doc, Some("\"a5\"")),
        "#set page(margin: 1cm, paper: \"a5\")\n\nAnn Jones\n"
    );
    assert_eq!(doc.doc_settings().paper.as_deref(), Some("a5"));

    // With nothing set yet, and back to nothing.
    let mut doc = open("Ann Jones\n");
    let made = set(&mut doc, Some("(85mm, 55mm)"));
    assert_eq!(made, "#set page(width: 85mm, height: 55mm)\n\nAnn Jones\n");
    assert!(!set(&mut doc, None).contains("mm"));
    assert_eq!(doc.doc_settings().paper, None);

    // What is no size is not written.
    for wrong in [
        "(1mm)",
        "(1mm, 0mm)",
        "(1mm, 2)",
        "(1mm, 2mm) + 1",
        "(a, b)",
    ] {
        assert!(doc.set_doc_setting("page", "paper", Some(wrong)).is_err());
    }
}

#[test]
fn bulleted_lists_have_a_sign_for_the_whole_document() {
    // Issue #493.
    let mut doc = open("- One\n- Two\n");
    let patch = doc.set_doc_setting("list", "marker", Some("[–]")).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().starts_with("#set list(marker: [–])\n"));
    assert_eq!(doc.doc_settings().bullet.as_deref(), Some("[–]"));
    let patch = doc.set_doc_setting("list", "marker", None).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.doc_settings().bullet, None);
    assert!(!doc.source().contains("marker"));
}
