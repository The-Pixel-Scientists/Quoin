//! A template's slots (#30, #31): reading them from the manifest, finding
//! what a document puts in each, and making room to write in an empty one.

use quoin_source::{Config, Document, EditError, SlotKind};

const MANIFEST: &str = r#"
[package]
name = "briefing"
version = "1.0.0"
entrypoint = "lib.typ"

[tool.quoin]
paragraph-styles = ["key-point"]

[[tool.quoin.slots]]
name = "title"
label = "Title"
hint = "what it is called"
kind = "line"

[[tool.quoin.slots]]
name = "cover-picture"
kind = "picture"

[[tool.quoin.slots]]
name = "body"
main = true
"#;

fn open(text: &str) -> Document {
    let mut config = Config::default();
    config.add_declarations(MANIFEST).unwrap();
    Document::open(text, config)
}

/// Opens a slot and applies the patch, answering the text with `|` where
/// the cursor goes.
fn opened(text: &str, name: &str) -> String {
    let mut doc = open(text);
    let (patch, caret) = doc.open_slot(name).unwrap();
    doc.apply(&patch).unwrap();
    let mut out = doc.source().to_string();
    // Typing there makes a paragraph of its own in that slot.
    let typed = doc.insert_text(caret, "New words").unwrap();
    doc.apply(&typed).unwrap();
    let slot = doc.slots().into_iter().find(|s| s.name == name).unwrap();
    assert!(slot.text.starts_with("New words"), "{:?}", doc.source());
    for other in doc.slots() {
        assert!(
            other.name == name || !other.text.contains("New words"),
            "{:?}",
            doc.source()
        );
    }
    out.insert(caret, '|');
    out
}

#[test]
fn a_manifest_declares_slots_with_labels_hints_and_kinds() {
    let slots = open("").slots();
    let brief: Vec<_> = slots
        .iter()
        .map(|s| (s.label.as_str(), s.hint.as_str(), s.kind, s.main))
        .collect();
    assert_eq!(
        brief,
        [
            ("Title", "what it is called", SlotKind::Line, false),
            ("Cover picture", "", SlotKind::Picture, false),
            ("Body", "", SlotKind::Text, true),
        ]
    );
    assert!(slots.iter().all(|s| s.empty && s.marker.is_none()));
}

#[test]
fn a_manifest_with_bad_slots_says_what_is_wrong() {
    for (slots, why) in [
        ("slots = 3", "list"),
        ("slots = [{ label = \"x\" }]", "name"),
        ("slots = [{ name = \"a b\" }]", "letters"),
        ("slots = [{ name = \"a\" }, { name = \"a\" }]", "two called"),
        ("slots = [{ name = \"a\", kind = \"song\" }]", "kind"),
    ] {
        let err = Config::default()
            .add_declarations(&format!("[tool.quoin]\n{slots}\n"))
            .unwrap_err();
        assert!(err.0.contains(why), "{slots}: {}", err.0);
    }
}

#[test]
fn a_slot_holds_every_block_up_to_the_next_marker() {
    let text = "#import \"template/lib.typ\": *\n#show: briefing\n\n#slot(\"title\")\n\nA *bold* title\n\n#slot(\"body\")\n\n= One\n\n- two\n- three\n\n#slot(\"extra\")\n\n#image(\"a.png\")\n";
    let doc = open(text);
    let slots = doc.slots();
    let of = |name: &str| slots.iter().find(|s| s.name == name).unwrap();
    assert_eq!(of("title").text, "A bold title");
    assert_eq!(&text[of("title").content.clone()], "\n\nA *bold* title\n\n");
    assert_eq!(of("body").text, "One two three");
    let run = open("#slot(\"body\")\n\n= One\n\nTwo *three*.\n").slots();
    assert_eq!(run[2].text, "One Two three.");
    assert!(of("cover-picture").empty && of("cover-picture").marker.is_none());
    // A name the template lacks is listed after its own.
    let extra = slots.last().unwrap();
    assert_eq!(
        (extra.name.as_str(), extra.declared, extra.empty),
        ("extra", false, false)
    );

    let marked: Vec<_> = doc.view().into_iter().filter_map(|b| b.slot).collect();
    assert_eq!(marked, ["title", "body", "extra"]);
}

#[test]
fn writing_before_the_first_marker_is_in_the_main_slot() {
    let text = "#show: briefing\n\nHello there\n\n#slot(\"title\")\n\nTitle\n";
    let slots = open(text).slots();
    assert_eq!(slots[2].text, "Hello there");
    assert_eq!(&text[slots[2].content.clone()], "\n\nHello there\n\n");
}

#[test]
fn a_template_starts_with_its_slots_empty() {
    let text = "#import \"template/lib.typ\": *\n#show: briefing\n\nEarly words\n\n#slot(\"title\")\n\nA title\n\n#slot(\"extra\")\n\n#image(\"a.png\")\n";
    assert_eq!(
        open(text).with_empty_slots().unwrap(),
        "#import \"template/lib.typ\": *\n#show: briefing\n\n\n\n#slot(\"title\")\n\n\n\n#slot(\"extra\")\n"
    );
    let plain = Document::open("Words\n", Config::default());
    assert_eq!(plain.with_empty_slots(), None);
}

#[test]
fn no_writing_stays_in_a_template_whatever_its_order() {
    // Before the first marker, though the main slot has a marker too.
    let early = "#show: briefing\n\nEarly words\n\n#slot(\"title\")\n\nA title\n\n#slot(\"body\")\n\nMore\n";
    assert_eq!(
        open(early).with_empty_slots().unwrap(),
        "#show: briefing\n\n\n\n#slot(\"title\")\n\n\n\n#slot(\"body\")\n"
    );
    // After a second marker of the same name.
    let twice = "#slot(\"body\")\n\nOne\n\n#slot(\"title\")\n\nA title\n\n#slot(\"body\")\n\nTwo\n";
    assert_eq!(
        open(twice).with_empty_slots().unwrap(),
        "#slot(\"body\")\n\n\n\n#slot(\"title\")\n\n\n\n#slot(\"body\")\n"
    );
}

#[test]
fn chapters_kept_in_other_files_are_writing() {
    let text = "#import \"template/lib.typ\": *\n#show: briefing\n\n#include \"one.typ\"\n#include \"two.typ\"\n";
    let doc = open(text);
    assert!(!doc.slots()[2].empty);
    assert_eq!(
        doc.with_empty_slots().unwrap(),
        "#import \"template/lib.typ\": *\n#show: briefing\n"
    );
    let marked = open("#show: briefing\n\n#include \"one.typ\"\n\n#slot(\"title\")\n\nA\n");
    assert_eq!(
        marked.with_empty_slots().unwrap(),
        "#show: briefing\n\n\n\n#slot(\"title\")\n"
    );
}

#[test]
fn only_a_bare_marker_at_the_top_counts() {
    let doc = open("Say #slot(\"title\") here\n\n- #slot(\"body\")\n\n#slot(title)\n");
    assert!(doc.view().iter().all(|b| b.slot.is_none()));
    // Without a template, `slot` is a stranger's function.
    let plain = Document::open("#slot(\"title\")\n\nWords\n", Config::default());
    assert!(plain.slots().is_empty());
    assert!(plain.view().iter().all(|b| b.slot.is_none()));
}

#[test]
fn a_paragraph_never_joins_a_marker() {
    let doc = open("One\n\n#slot(\"title\")\n\nTwo\n");
    assert_eq!(doc.join_with_next(0), Err(EditError::NoNeighbour));
    assert_eq!(doc.join_with_next(2), Err(EditError::NoNeighbour));
}

#[test]
fn opening_an_empty_slot_makes_a_line_to_write_on() {
    assert_eq!(
        opened("#slot(\"title\")\n\n#slot(\"body\")\n\nWords\n", "title"),
        "#slot(\"title\")\n\n|\n\n#slot(\"body\")\n\nWords\n"
    );
    assert_eq!(
        opened("#slot(\"title\")", "title"),
        "#slot(\"title\")\n\n|\n"
    );
    assert_eq!(
        opened("#slot(\"title\")\n", "title"),
        "#slot(\"title\")\n\n|\n"
    );
    // Room already: nothing changes.
    let roomy = "#slot(\"title\")\n\n\n\n#slot(\"body\")\n\nWords\n";
    assert_eq!(opened(roomy, "title").replace('|', ""), roomy);
}

#[test]
fn opening_a_slot_with_no_marker_adds_it_in_the_templates_order() {
    assert_eq!(
        opened(
            "#slot(\"title\")\n\nT\n\n#slot(\"body\")\n\nWords\n",
            "cover-picture"
        ),
        "#slot(\"title\")\n\nT\n\n#slot(\"cover-picture\")\n\n|\n\n#slot(\"body\")\n\nWords\n"
    );
    assert_eq!(
        opened("#slot(\"title\")\n\nT\n", "body"),
        "#slot(\"title\")\n\nT\n\n#slot(\"body\")\n\n|\n"
    );
    assert_eq!(
        open("Words\n").open_slot("song"),
        Err(EditError::UnknownSlot)
    );
}

#[test]
fn opening_a_filled_slot_goes_to_its_start() {
    let text = "#slot(\"title\")\n\nT\n";
    let doc = open(text);
    let (patch, caret) = doc.open_slot("title").unwrap();
    assert!(patch.range.is_empty() && patch.text.is_empty());
    assert_eq!(&text[caret..], "T\n");
}

#[test]
fn the_writing_goes_on_in_the_next_slot_after_a_picture_in_its_own() {
    let marker = "#slot(\"title\")\n\nT\n\n#slot(\"cover-picture\")\n\n";
    let goes_on = |rest: &str, at: usize| {
        let doc = open(&format!("{marker}{rest}"));
        let patch = doc.insert_block(at, "#image(\"a.png\")").unwrap();
        doc.past_picture_slot(at, &patch).map(|caret| {
            let mut made = doc.source().to_string();
            made.replace_range(patch.range, &patch.text);
            made.insert(caret, '|');
            made
        })
    };
    assert_eq!(
        goes_on("\n\n#slot(\"body\")\n\nWords\n", marker.len()).unwrap(),
        format!("{marker}#image(\"a.png\")\n\n#slot(\"body\")\n\n|Words\n")
    );
    // Not from another slot, nor to one with no line to write on.
    let title = marker.find('T').unwrap() + 1;
    assert_eq!(goes_on("\n\n#slot(\"body\")\n\nWords\n", title), None);
    assert_eq!(goes_on("\n\n#slot(\"body\")", marker.len()), None);
    assert_eq!(goes_on("\n\n", marker.len()), None);
}
