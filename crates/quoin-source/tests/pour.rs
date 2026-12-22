//! Putting text, pictures and moved writing in a template's slots (#31).

use quoin_source::{Config, Document, EditError, Patch};

const MANIFEST: &str = r#"
[package]
name = "briefing"
version = "1.0.0"
entrypoint = "lib.typ"

[tool.quoin]
functions = ["slot"]

[[tool.quoin.slots]]
name = "title"
kind = "line"

[[tool.quoin.slots]]
name = "cover"
kind = "picture"

[[tool.quoin.slots]]
name = "body"
main = true
"#;

const FULL: &str = "#import \"template/lib.typ\": *\n#show: briefing\n\n#slot(\"title\")\n\nA *bold* title\n\n#slot(\"cover\")\n\n#slot(\"body\")\n\n= One\n\nFirst words, then more.\n\n- two\n  - nested\n- three\n\n#mystery(1)\n";

fn open(text: &str) -> Document {
    let mut config = Config::default();
    config.add_declarations(MANIFEST).unwrap();
    Document::open(text, config)
}

/// Applies the answer, checks that it goes back and forth, and answers the
/// text with `|` at the cursor.
fn applied(text: &str, answer: Result<(Patch, usize), EditError>) -> String {
    let mut doc = open(text);
    let (patch, caret) = answer.unwrap();
    let back = doc.apply_locked(&patch).unwrap();
    let after = doc.source().to_string();
    let again = doc.apply_locked(&back).unwrap();
    assert_eq!(doc.source(), text);
    doc.apply_locked(&again).unwrap();
    assert_eq!(doc.source(), after);
    format!("{}|{}", &after[..caret], &after[caret..])
}

fn moved(text: &str, what: &str, to: &str) -> String {
    let from = text.find(what).unwrap();
    applied(text, open(text).move_to_slot(from..from + what.len(), to))
}

fn pour(text: &str, words: &str, to: &str) -> String {
    applied(text, open(text).text_to_slot(to, words))
}

#[test]
fn text_goes_to_the_end_of_a_slot_as_plain_words() {
    assert_eq!(
        pour(
            "#slot(\"title\")\n\n#slot(\"body\")\n\nOld\n",
            "New *x*\nand",
            "title"
        ),
        "#slot(\"title\")\n\nNew \\*x\\* and|\n\n#slot(\"body\")\n\nOld\n"
    );
    assert_eq!(
        pour(
            "#slot(\"title\")\n\nT\n\n#slot(\"body\")\n\nOld\n",
            "New",
            "body"
        ),
        "#slot(\"title\")\n\nT\n\n#slot(\"body\")\n\nOld\n\nNew|\n"
    );
    assert_eq!(
        pour(
            "#slot(\"body\")\n\nOld\n\n#slot(\"title\")\n\nT\n",
            "One.\n\nTwo.\n",
            "body"
        ),
        "#slot(\"body\")\n\nOld\n\nOne.\n\nTwo.|\n\n#slot(\"title\")\n\nT\n"
    );
    // A slot with no marker gets one.
    assert_eq!(
        pour("#slot(\"body\")\n\nOld\n", "New", "title"),
        "#slot(\"title\")\n\nNew|\n\n#slot(\"body\")\n\nOld\n"
    );
    assert_eq!(
        open(FULL).text_to_slot("title", " \n "),
        Err(EditError::NothingToMove)
    );
    assert_eq!(
        open(FULL).text_to_slot("song", "x"),
        Err(EditError::UnknownSlot)
    );
}

#[test]
fn a_picture_takes_the_place_of_the_one_in_a_picture_slot() {
    let one = applied(
        FULL,
        open(FULL).picture_to_slot("cover", "assets/a \"b\".png"),
    );
    assert!(
        one.contains("#slot(\"cover\")\n\n|#image(\"/assets/a \\\"b\\\".png\")\n\n#slot(\"body\")"),
        "{one}"
    );
    let has = "#slot(\"cover\")\n\n#figure(image(\"/a.png\", width: 50%, alt: \"A cat\"), caption: [Cat])\n\n#slot(\"body\")\n\nWords\n";
    assert_eq!(
        applied(has, open(has).picture_to_slot("cover", "b.png")),
        "#slot(\"cover\")\n\n#figure(|image(\"/b.png\", width: 50%), caption: [Cat])\n\n#slot(\"body\")\n\nWords\n"
    );
    // In a slot for writing the picture comes after what is there.
    let end = applied(has, open(has).picture_to_slot("body", "b.png"));
    assert!(end.ends_with("Words\n\n|#image(\"/b.png\")\n"), "{end}");
}

#[test]
fn some_words_of_a_paragraph_move_on_their_own() {
    let out = moved(FULL, "First words, ", "title");
    assert!(
        out.contains("A *bold* title\n\nFirst words,|\n\n#slot(\"cover\")"),
        "{out}"
    );
    assert!(out.contains("= One\n\nthen more.\n\n- two"), "{out}");
    // Words that would read as a heading or a list on their own do not.
    let text = "#slot(\"title\")\n\n#slot(\"body\")\n\nSay 1. x\n\nSet a = b\n";
    let out = moved(text, "1. x", "title");
    assert!(out.contains("#slot(\"title\")\n\n1\\. x|"), "{out}");
    let out = moved(text, "= b", "title");
    assert!(out.contains("#slot(\"title\")\n\n\\= b|"), "{out}");
}

#[test]
fn a_picture_inside_a_figure_moves_with_its_figure() {
    for figure in [
        "#figure(image(\"a.png\"))",
        "#figure(caption: [Cat], image(\"a.png\"))",
        "#figure(image(\"a.png\"), caption: [Cat])",
    ] {
        let text = format!("#slot(\"cover\")\n\n#slot(\"body\")\n\n{figure}\n");
        assert_eq!(
            moved(&text, "image(\"a.png\")", "cover"),
            format!("#slot(\"cover\")\n\n{figure}|\n\n#slot(\"body\")\n")
        );
    }
    let text = "#slot(\"cover\")\n\n#slot(\"body\")\n\nSee #image(\"a.png\") here\n";
    // Without its `#` a call is only words, so the paragraph goes whole.
    let out = moved(text, "image(\"a.png\")", "cover");
    assert!(
        out.contains("cover\")\n\nSee #image(\"a.png\") here|"),
        "{out}"
    );
    let out = moved(text, "#image(\"a.png\")", "cover");
    assert!(out.contains("cover\")\n\n#image(\"a.png\")|"), "{out}");
}

#[test]
fn words_beside_a_move_stay_words() {
    let text = "#slot(\"title\")\n\n#slot(\"body\")\n\nFounded 1999. Then closed\n\nTotal = 5 --- or more\n";
    let out = moved(text, "Founded ", "title");
    assert!(out.contains("body\")\n\n1999\\. Then closed"), "{out}");
    let out = moved(text, "Total ", "title");
    assert!(out.contains("\n\n\\= 5 --- or more"), "{out}");
    // A dash is a dash wherever it stands.
    let out = moved(text, "--- or more", "title");
    assert!(out.contains("title\")\n\n--- or more|"), "{out}");
}

#[test]
fn whole_blocks_move_as_they_are_written() {
    let out = moved(FULL, "First words, then more.", "title");
    assert!(
        out.contains("title\n\nFirst words, then more.|\n\n#slot(\"cover\")"),
        "{out}"
    );
    assert!(out.contains("= One\n\n- two"), "{out}");
    // Half a bold phrase takes its paragraph with it.
    let out = moved(FULL, "A *bo", "body");
    assert!(
        out.contains("#slot(\"title\")\n\n#slot(\"cover\")"),
        "{out}"
    );
    assert!(out.ends_with("#mystery(1)\n\nA *bold* title|\n"), "{out}");
    // A list item goes with what is under it, and the list stays one list.
    let out = moved(FULL, "two", "title");
    assert!(out.contains("title\n\n- two\n  - nested|\n\n"), "{out}");
    assert!(out.contains("more.\n\n- three\n\n"), "{out}");
    let out = moved(FULL, "nested", "cover");
    assert!(out.contains("#slot(\"cover\")\n\n- nested|\n\n"), "{out}");
    assert!(out.contains("- two\n- three"), "{out}");
    // Several blocks, and Typst the editor leaves alone, move unchanged.
    let from = FULL.find("words, ").unwrap();
    let out = applied(FULL, open(FULL).move_to_slot(from..FULL.len(), "cover"));
    assert!(
        out.contains(
            "#slot(\"cover\")\n\nFirst words, then more.\n\n- two\n  - nested\n- three\n\n#mystery(1)|\n\n#slot(\"body\")\n\n= One\n"
        ),
        "{out}"
    );
}

#[test]
fn a_heading_in_a_slot_for_a_line_becomes_plain_words() {
    let out = moved(FULL, "One", "title");
    assert!(
        out.contains("A *bold* title\n\nOne|\n\n#slot(\"cover\")"),
        "{out}"
    );
    let out = moved(FULL, "One", "cover");
    assert!(out.contains("#slot(\"cover\")\n\n= One|"), "{out}");
}

#[test]
fn markers_and_settings_stay_put() {
    let doc = open(FULL);
    let title = FULL.find("title\n").unwrap();
    assert_eq!(
        doc.move_to_slot(title..FULL.find("words").unwrap(), "body"),
        Err(EditError::SeveralSlots)
    );
    let show = FULL.find("#show").unwrap();
    assert_eq!(
        doc.move_to_slot(show..show + 5, "body"),
        Err(EditError::Locked)
    );
    assert_eq!(
        doc.move_to_slot(title..title, "body"),
        Err(EditError::NothingToMove)
    );
}
