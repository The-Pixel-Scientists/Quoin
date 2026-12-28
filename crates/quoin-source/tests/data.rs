//! Live data (#27): what the mapper writes, reads back and refuses.

use quoin_source::{ChartKind, Config, DataItem, Document, NumberStyle, Row};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn words(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn share() -> DataItem {
    DataItem::Cell {
        file: "data/survey.csv".into(),
        at: vec![],
        column: "share".into(),
        row: Row::Name("Wales".into()),
        style: NumberStyle {
            percent: true,
            ..Default::default()
        },
    }
}

fn chart() -> DataItem {
    DataItem::Chart {
        file: "data/survey.csv".into(),
        at: vec![],
        kind: ChartKind::Bar,
        x: "region".into(),
        y: words(&["share"]),
        names: None,
        x_title: None,
        y_title: Some("Share".into()),
        style: NumberStyle::default(),
    }
}

/// Inserts and applies, checking the undo gives the source back.
fn put(source: &str, at: usize, item: &DataItem, caption: &str) -> String {
    let mut doc = open(source);
    let patch = doc.insert_data(at, item, caption, "").unwrap();
    let undo = doc.apply(&patch).unwrap();
    let after = doc.source().to_string();
    assert_eq!(doc.data_uses().last().unwrap().item.as_ref(), Some(item));
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), source);
    after
}

const VALUE: &str =
    r##"#data-value("/data/survey.csv", row: "Wales", column: "share", percent: true)"##;
const FIGURE: &str = "#figure(\n  data-chart(\"/data/survey.csv\", kind: \"bar\", x: \"region\", y: \"share\", y-title: \"Share\"),\n  caption: [By region],\n)";

#[test]
fn a_value_goes_into_the_sentence() {
    let s = "In Wales  agreed.\n";
    assert_eq!(
        put(s, 9, &share(), ""),
        format!("In Wales {VALUE} agreed.\n")
    );
    // Text that would carry the call on is kept apart.
    assert_eq!(put("a.b", 1, &share(), ""), format!("a{VALUE};.b"));
    assert_eq!(put("a.", 1, &share(), ""), format!("a{VALUE}."));
}

#[test]
fn a_chart_is_a_block_of_its_own_wherever_it_is_asked_for() {
    let put = |s: &str, at| put(s, at, &chart(), "By region");
    // An empty document, the end of one, and the start of a paragraph.
    assert_eq!(put("", 0), FIGURE);
    assert_eq!(put("One.\n", 4), format!("One.\n\n{FIGURE}\n"));
    assert_eq!(put("One.\n", 0), format!("{FIGURE}\n\nOne.\n"));
    // In the middle of a paragraph the text splits around it.
    assert_eq!(
        put("One two.\n\nThree.\n", 3),
        format!("One\n\n{FIGURE}\n\ntwo.\n\nThree.\n")
    );
    // In the middle of a word it goes after the word.
    assert_eq!(
        put("One two.\n\nThree.\n", 2),
        format!("One\n\n{FIGURE}\n\ntwo.\n\nThree.\n")
    );
    assert_eq!(
        put("I don't know.\n", 4),
        format!("I don't\n\n{FIGURE}\n\nknow.\n")
    );
    // Between paragraphs nothing doubles up.
    assert_eq!(
        put("One.\n\nTwo.\n", 4),
        format!("One.\n\n{FIGURE}\n\nTwo.\n")
    );
    // A heading, bold text and a list stay whole.
    assert_eq!(
        put("= Results\nText.\n", 5),
        format!("= Results\n\n{FIGURE}\n\nText.\n")
    );
    assert_eq!(
        put("Some *bold words* here.\n", 9),
        format!("Some *bold words* here.\n\n{FIGURE}\n")
    );
    assert_eq!(
        put("- a\n  - b\n- c\n\nText.\n", 3),
        format!("- a\n  - b\n- c\n\n{FIGURE}\n\nText.\n")
    );
    // The blank line Return leaves.
    assert_eq!(
        put("One.\n\n\nTwo.\n", 6),
        format!("One.\n\n{FIGURE}\n\nTwo.\n")
    );
    // Inside another figure's caption it goes after that figure.
    let s = "#figure(image(\"a.png\"), caption: [Words])\n";
    assert_eq!(
        put(s, s.find("ords").unwrap()),
        format!("{}\n\n{FIGURE}\n", s.trim_end())
    );
}

#[test]
fn a_caption_is_escaped_and_alt_text_is_a_string() {
    let doc = open("");
    let patch = doc
        .insert_data(0, &chart(), "50% *more* [sic]", "Bars \"by\" region")
        .unwrap();
    assert!(patch.text.contains(r"caption: [50% \*more\* \[sic\]]"));
    assert!(patch.text.contains(r#"alt: "Bars \"by\" region""#));
}

#[test]
fn what_is_written_reads_back_the_same() {
    let style = NumberStyle {
        digits: Some(1),
        percent: true,
        thousands: Some(",".into()),
    };
    for item in [
        share(),
        chart(),
        DataItem::Value {
            file: "r.json".into(),
            at: words(&["waves", "2", "n"]),
            style: style.clone(),
        },
        DataItem::Value {
            file: "r \"x\".json".into(),
            at: words(&["a.b"]),
            style: style.clone(),
        },
        DataItem::Cell {
            file: "r.json".into(),
            at: words(&["waves"]),
            column: "n".into(),
            row: Row::Number(2),
            style: NumberStyle::default(),
        },
        DataItem::Table {
            file: "a.csv".into(),
            at: vec![],
            columns: Some(words(&["share"])),
            headings: Some(words(&["Share, 2025"])),
            rows: Some(10),
            style,
        },
        DataItem::Table {
            file: "a.csv".into(),
            at: words(&["x.y", "z"]),
            columns: None,
            headings: None,
            rows: None,
            style: NumberStyle::default(),
        },
    ] {
        let source = format!("#{}", item.to_call());
        let doc = open(&source);
        assert_eq!(doc.error_count(), 0, "{source}");
        let uses = doc.data_uses();
        assert_eq!(uses.len(), 1, "{source}");
        assert_eq!(uses[0].item.as_ref(), Some(&item), "{source}");
        assert_eq!(uses[0].range, 1..source.len());
        // The editor owns all of it.
        assert_eq!(doc.coverage().locked, 0, "{source}");
    }
}

#[test]
fn changing_a_call_keeps_what_was_added_by_hand() {
    let s = "#data-chart(\"/a.csv\", kind: \"line\", x: \"a\", y: (\"b\", \"c\"), height: 4cm, colours: (red, blue))\n";
    let mut doc = open(s);
    let range = doc.data_uses()[0].range.clone();
    let patch = doc.replace_data(range, &chart()).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "#data-chart(\"/data/survey.csv\", kind: \"bar\", x: \"region\", y: \"share\", y-title: \"Share\", height: 4cm, colours: (red, blue))\n"
    );
}

#[test]
fn another_function_does_not_get_arguments_it_would_refuse() {
    let s = "#data-chart(\"/a.csv\", kind: \"line\", x: \"a\", y: \"b\", height: 4cm)\n";
    let mut doc = open(s);
    let range = doc.data_uses()[0].range.clone();
    let table = DataItem::Table {
        file: "a.csv".into(),
        at: vec![],
        columns: None,
        headings: None,
        rows: None,
        style: Default::default(),
    };
    let patch = doc.replace_data(range, &table).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "#data-table(\"/a.csv\")\n");
}

#[test]
fn a_call_with_code_in_it_is_found_and_not_guessed_at() {
    for s in [
        "#data-value(file, \"n\")",
        "#data-value(\"/a.json\", \"n\", digits: places)",
        "#data-chart(\"/a.csv\", x: \"a\", y: ..cols)",
        "#data-value(\"/a.csv\", row: 1)",
    ] {
        let doc = open(s);
        assert_eq!(doc.data_uses().len(), 1, "{s}");
        assert_eq!(doc.data_uses()[0].item, None, "{s}");
    }
    // A mention in raw text is not a use.
    assert!(open("`#data-value(\"a\", \"b\")`").data_uses().is_empty());
}

fn imported(s: &str) -> String {
    let mut doc = open(s);
    if let Some(p) = doc.import_data(false) {
        let undo = doc.apply_locked(&p).unwrap();
        let after = doc.source().to_string();
        assert_eq!(doc.import_data(false), None, "{after}");
        doc.apply_locked(&undo).unwrap();
        assert_eq!(doc.source(), s);
        return after;
    }
    s.to_string()
}

#[test]
fn the_import_goes_at_the_top_once() {
    const LINE: &str = "#import \"/quoin-data.typ\": data-value, data-table, data-chart\n";
    assert_eq!(imported("Text.\n"), format!("{LINE}\nText.\n"));
    assert_eq!(imported(""), format!("{LINE}\n"));
    assert_eq!(
        imported("// Mine.\n\n#set page(\"a4\")\n\nText.\n"),
        format!("// Mine.\n\n{LINE}#set page(\"a4\")\n\nText.\n")
    );
    // What is there already is used, and added to where it falls short.
    let star = "#import \"quoin-data.typ\": *\nText.\n";
    assert_eq!(imported(star), star);
    assert_eq!(
        imported("#set page(\"a4\")\n#import \"/quoin-data.typ\": data-value\nText.\n"),
        format!("#set page(\"a4\")\n{LINE}Text.\n")
    );
}

#[test]
fn what_each_copy_takes_from_its_row_is_written_and_read_back() {
    let item = DataItem::Each {
        file: "people.csv".into(),
        at: vec!["staff".into(), "a.b".into()],
        column: "First \"name\"".into(),
        style: NumberStyle {
            digits: Some(1),
            ..NumberStyle::default()
        },
    };
    let call = item.to_call();
    assert_eq!(
        call,
        r#"data-each("/people.csv", "First \"name\"", at: ("staff", "a.b"), digits: 1)"#
    );
    let doc = open(&format!("Dear #{call},\n"));
    let used = doc.data_uses();
    assert_eq!(used[0].item.as_ref(), Some(&item));

    // The function comes into the import only where it is used.
    let import = |text: &str, each| {
        let mut doc = open(text);
        let patch = doc.import_data(each)?;
        doc.apply_locked(&patch).unwrap();
        Some(doc.source().to_string())
    };
    let one = import("Dear\n", false).unwrap();
    assert!(!one.contains("data-each"), "{one}");
    assert_eq!(import(&one, false), None);
    let both = import(&one, true).unwrap();
    assert!(both.contains("data-chart, data-each"), "{both}");
    assert_eq!(import(&both, true), None);
    assert_eq!(import(&both, false), None);
}

#[test]
fn a_document_with_copies_closes_empty_lines() {
    // #451. The rule goes under the import, whatever comes after it.
    let with = |text: &str| {
        let mut doc = open(text);
        for patch in [doc.import_data(true), None] {
            if let Some(patch) = patch.or_else(|| doc.close_empty_lines()) {
                doc.apply_locked(&patch).unwrap();
            }
        }
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        assert_eq!(doc.close_empty_lines(), None, "{}", doc.source());
        doc.source().to_string()
    };
    for (was, after) in [
        ("Dear\n", "\n#show par: data-lines\n\nDear\n"),
        (
            "#set page(paper: \"a4\")\n\nDear\n",
            "\n#show par: data-lines\n#set page(paper: \"a4\")\n\nDear\n",
        ),
        ("", "\n#show par: data-lines\n\n"),
    ] {
        let now = with(was);
        assert!(
            now.starts_with("#import \"/quoin-data.typ\": ")
                && now.ends_with(&format!("data-each, data-lines{after}")),
            "{now}"
        );
    }
    // Nothing without the import.
    assert_eq!(open("Dear\n").close_empty_lines(), None);
}
