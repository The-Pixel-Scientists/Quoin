//! Styles a document makes for itself (#305).

use quoin_source::{
    Config, Document, STYLES_FILE, StyleLook, StyleSide, own_styles, style_label, style_name,
    with_next, with_style,
};

fn everything() -> StyleLook {
    StyleLook {
        font: Some("Source Sans 3".into()),
        size: Some(13.5),
        bold: true,
        italic: true,
        underline: true,
        strike: true,
        small_caps: true,
        highlight: true,
        colour: Some("#1f5fa8".into()),
        align: Some(StyleSide::Center),
        fill: Some("#eef4fb".into()),
        bar: Some("#1f5fa8".into()),
        indent: Some(1.25),
        hang: Some(1.27),
    }
}

#[test]
fn a_look_reads_back_as_it_was_written() {
    let words = StyleLook {
        align: None,
        fill: None,
        bar: None,
        indent: None,
        hang: None,
        ..everything()
    };
    let file = with_style("", "key-finding", true, &everything());
    let file = with_style(&file, "term", false, &words);
    let file = with_style(&file, "plain", true, &StyleLook::default());
    let read = own_styles(&file);
    let all: Vec<_> = read
        .iter()
        .map(|s| (s.name.as_str(), s.paragraph))
        .collect();
    assert_eq!(
        all,
        [("key-finding", true), ("term", false), ("plain", true)]
    );
    assert_eq!(read[0].look, Some(everything()));
    assert_eq!(read[1].look, Some(words));
    assert_eq!(read[2].look, Some(StyleLook::default()));
    // Headings in a dark box are as light as its words (issue #549).
    let dark = StyleLook {
        fill: Some("#1f3864".into()),
        colour: Some("#ffffff".into()),
        ..everything()
    };
    let file = with_style("", "panel", true, &dark);
    assert!(file.contains("show heading: set text(fill: rgb(\"#ffffff\"))"));
    assert_eq!(own_styles(&file)[0].look, Some(dark));
}

#[test]
fn changing_one_leaves_the_rest_as_it_is() {
    let file = "// Mine.\n#let term(body) = emph(body) // why\n\n#let odd(body, n) = body\n#let own(it) = rotate(3deg, it)\n";
    let read = own_styles(file);
    assert_eq!(read.len(), 2);
    // What Quoin does not write is a style, and not one it can show or change.
    assert!(read.iter().all(|s| s.look.is_none()));
    let look = StyleLook {
        italic: true,
        ..StyleLook::default()
    };
    assert_eq!(
        with_style(file, "term", false, &look),
        file.replace("emph(body)", "text(style: \"italic\", body)")
    );
    assert!(with_style(file, "new", false, &look).starts_with(file.trim_end()));
}

/// Changing one of these would lose what the window has no box for.
#[test]
fn what_quoin_would_write_otherwise_is_left_alone() {
    for body in [
        "block(width: 60%, body)",
        "block(fill: rgb(\"#eef4fb\"), body)",
        "block(width: 100%, inset: 20pt, fill: rgb(\"#eef4fb\"), body)",
        "block(width: 100%, inset: 8pt, stroke: (left: 5pt + rgb(\"#1f5fa8\")), body)",
        "text(size: 12pt, /* as the board asked */ body)",
        "text(size: 12pt, text(size: 14pt, body))",
    ] {
        let read = own_styles(&format!("#let mine(body) = {body}\n"));
        assert!(read[0].look.is_none(), "{body}");
    }
    // Spaces, lines and capitals say nothing of how it looks.
    let read = own_styles(
        "#let mine(body) = block(\n  width: 100%, inset: 8pt,\n  fill: rgb(\"#EEF4FB\"), body)\n",
    );
    let look = read[0].look.as_ref().unwrap();
    assert_eq!(look.fill.as_deref(), Some("#eef4fb"));
}

#[test]
fn what_is_sent_never_becomes_other_typst() {
    let look = StyleLook {
        font: Some("A\", evil: read(\"/x\")".into()),
        size: Some(f64::NAN),
        colour: Some("#12345\"".into()),
        fill: Some("red".into()),
        indent: Some(-3.0),
        ..StyleLook::default()
    };
    assert_eq!(
        look.typst(true),
        "block(width: 100%, text(font: \"A\\\", evil: read(\\\"/x\\\")\", body))"
    );
}

#[test]
fn a_name_reads_back_as_it_was_given() {
    for (words, name) in [
        ("Key finding", "key-finding"),
        ("KPI note", "KPI-note"),
        ("  Aside, small ", "aside-small"),
        ("Übung", "übung"),
        ("2nd level", "style-2nd-level"),
        ("If", "style-if"),
    ] {
        assert_eq!(style_name(words).as_deref(), Some(name));
    }
    assert_eq!(style_label("key-finding"), "Key finding");
    assert_eq!(style_label("KPI-note"), "KPI note");
    assert_eq!(style_name(" !? "), None);
}

#[test]
fn a_style_is_offered_shown_and_brought_in_where_it_is_used() {
    let file = with_style("", "key-finding", true, &everything());
    let file = with_style(&file, "term", false, &StyleLook::default());
    let mut config = Config::default();
    config.add_own_styles(&file);
    let mut doc = Document::open("= One\n\nSome words here.\n", config);
    assert_eq!(doc.styles().paragraph[0].look, Some(everything()));
    let patch = doc.set_paragraph_style(2, Some("key-finding")).unwrap();
    doc.apply(&patch).unwrap();
    let import = doc.import_style("key-finding").unwrap();
    doc.apply_locked(&import).unwrap();
    assert_eq!(
        doc.source(),
        format!(
            "#import \"/{STYLES_FILE}\": key-finding\n\n= One\n\n#key-finding[Some words here.]\n"
        )
    );
    assert_eq!(doc.import_style("key-finding"), None);
    let import = doc.import_style("term").unwrap();
    doc.apply_locked(&import).unwrap();
    assert!(doc.source().contains("\": key-finding, term\n"));

    // One from the template is there already.
    assert_eq!(doc.import_style("note"), None);
    doc.use_own_styles("");
    assert!(doc.styles().paragraph.is_empty());
}

#[test]
fn a_style_says_which_comes_after_it() {
    // #520, in a comment that Typst passes over.
    let look = StyleLook::default();
    let file = with_style("", "who", true, &look);
    let file = with_style(&file, "speech", true, &look);
    let next = |file: &str, name: &str| {
        let all = own_styles(file).into_iter();
        all.filter(|s| s.name == name).find_map(|s| s.next)
    };
    assert_eq!(next(&file, "who"), None);
    let said = with_next(&file, "who", Some("speech"));
    assert!(said.contains("body) // next: speech\n"), "{said}");
    assert_eq!(next(&said, "who").as_deref(), Some("speech"));
    assert_eq!(with_next(&said, "who", Some("speech")), said);
    // How it looks can change under it.
    let bold = StyleLook { bold: true, ..look };
    let changed = with_style(&said, "who", true, &bold);
    assert_eq!(next(&changed, "who").as_deref(), Some("speech"));
    let none = with_next(&said, "who", Some("none"));
    assert_eq!(next(&none, "who").as_deref(), Some("none"));
    assert_eq!(with_next(&none, "who", None), file);
    // Itself is what it does anyway, and one that is not there says nothing.
    assert_eq!(with_next(&file, "who", Some("who")), file);
    assert_eq!(with_next(&file, "gone", Some("who")), file);
    // What a person wrote on the line stays.
    let own = "#let term(body) = emph(body) // why\n#let b(body) = body\n";
    let said = with_next(own, "term", Some("b"));
    let line = "#let term(body) = emph(body) // next: b // why\n";
    assert!(said.starts_with(line), "{said}");
    assert_eq!(next(&said, "term").as_deref(), Some("b"));
    assert_eq!(with_next(&said, "term", None), own);
}

#[test]
fn return_goes_on_with_the_style_that_comes_after() {
    let block =
        |name: &str, next: &str| format!("#let {name}(body) = block(body) // next: {next}\n");
    let file = [
        block("who", "speech"),
        block("speech", "who"),
        block("aside", "none"),
        block("lost", "gone"),
    ];
    let open = |source: &str| {
        let mut config = Config::default();
        config.add_own_styles(&file.concat());
        Document::open(source, config)
    };
    let styles = open("").styles().paragraph;
    let next: Vec<_> = styles.iter().map(|s| s.next.as_deref()).collect();
    assert_eq!(next, [Some("speech"), Some("who"), Some("none"), None]);
    for (before, after) in [
        (
            "#who[ROSA|]\n\nEnd.\n",
            "#who[ROSA]\n\n#speech[|]\n\nEnd.\n",
        ),
        ("#speech[Hello.|]", "#speech[Hello.]\n\n#who[|]"),
        ("#who[*ROSA|*]\n", "#who[*ROSA*]\n\n#speech[|]\n"),
        ("#aside[Fog.|]\n\nEnd.\n", "#aside[Fog.]\n\n|\n\nEnd.\n"),
        ("#lost[Fog.|]\n", "#lost[Fog.]\n\n#lost[|]\n"),
        // Within one it parts the words, and an empty one goes.
        ("#who[RO|SA]\n", "#who[RO]\n\n#who[|SA]\n"),
        ("#who[ROSA]\n\n#speech[|]\n", "#who[ROSA]\n\n|\n"),
    ] {
        let at = before.find('|').unwrap();
        let (patch, caret) = open(&before.replace('|', ""))
            .split_styled(at)
            .unwrap()
            .unwrap();
        let mut made = before.replace('|', "");
        made.replace_range(patch.range, &patch.text);
        made.insert(caret, '|');
        assert_eq!(made, after, "{before}");
    }
}
