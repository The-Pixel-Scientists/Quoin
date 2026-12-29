// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pages are made where something points at nothing, and it is said (issue
//! #400).

use std::path::Path;

use quoin_compile::{Compiler, Diagnostic, ExportFormat, Fix, Location};

fn open(folder: &Path, text: &str) -> Compiler {
    std::fs::write(folder.join("main.typ"), text).unwrap();
    Compiler::open(&Location::find(folder).unwrap()).unwrap()
}

/// The words on the first page, and what is said, which has to be all
/// warnings.
fn pages(doc: &mut Compiler) -> (String, Vec<Diagnostic>) {
    let made = doc.compile(&Default::default());
    assert!(made.pages.is_some(), "{:?}", made.diagnostics);
    let words = doc.page_text(0).unwrap().replace('\u{ad}', "");
    (words, made.diagnostics)
}

#[test]
fn a_reference_to_what_was_deleted_says_so_and_the_pages_go_on() {
    let folder = tempfile::tempdir().unwrap();
    let whole = "See @tab:ports[Table] and #ref(<tab:ports>). As #link(<tab:ports>)[the ports] and #cite(<ada>) say.@x\n\n#figure(table([Leith]), caption: [Ports]) <tab:ports>\n\nLast words.\n";
    let cut = whole.find("#figure").unwrap()..whole.find("Last").unwrap();
    let mut without = whole.to_owned();
    without.replace_range(cut, "");
    let mut doc = open(folder.path(), &without);
    let (words, said) = pages(&mut doc);
    assert!(words.contains("See ?? and ??."), "{words}");
    assert!(words.contains("As the ports and ?? say.??"), "{words}");
    assert!(words.contains("Last words."), "{words}");
    let of: Vec<_> = said
        .iter()
        .map(|d| {
            let (from, to) = d.range.unwrap();
            &without[from..to]
        })
        .collect();
    let places = [
        "@tab:ports[Table]",
        "ref(<tab:ports>)",
        "link(<tab:ports>)[the ports]",
        "cite(<ada>)",
        "@x",
    ];
    assert_eq!(of, places);
    assert!(said[0].message.contains("“tab:ports”"), "{said:?}");
    // The text is as it was written, and so are the places in it.
    assert_eq!(doc.source("main.typ").unwrap(), without);
    assert!(
        !doc.jump_from_cursor("main.typ", without.len() - 3)
            .is_empty()
    );

    // Typed on, and then the table is put back.
    doc.set_source("main.typ", &without.replace("Last", "The last"))
        .unwrap();
    assert_eq!(pages(&mut doc).1.len(), 5);
    doc.set_source("main.typ", whole).unwrap();
    let (words, said) = pages(&mut doc);
    assert!(
        words.contains("See  Table\u{a0}1  and  Table\u{a0}1 ."),
        "{words}"
    );
    assert_eq!(said.len(), 2, "{said:?}");
}

#[test]
fn citations_without_their_list_are_one_thing_to_put_right() {
    let folder = tempfile::tempdir().unwrap();
    let sources = "@book{ada,\n  title = {Notes},\n  author = {Lovelace, Ada},\n}\n@book{bea, title = {Tides}, author = {Bell, Bea}}\n";
    std::fs::write(folder.path().join("sources.bib"), sources).unwrap();
    let mut doc = open(
        folder.path(),
        "As @ada and @bea and @ada[p. 2] say, and @cat.\n",
    );
    let (words, said) = pages(&mut doc);
    assert!(
        words.contains("As ?? and ?? and ?? say, and ??."),
        "{words}"
    );
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[0].fix, Some(Fix::Sources("sources.bib".into())));
    assert_eq!(said[1].fix, Some(Fix::Pointer));
    let list = "As @ada and @bea and @ada[p. 2] say.\n\n#bibliography(\"sources.bib\")\n";
    doc.set_source("main.typ", list).unwrap();
    let (words, said) = pages(&mut doc);
    assert!(words.contains("As  [1]  and  [2] "), "{words}");
    assert_eq!(said, []);
}

#[test]
fn an_export_goes_on_too_and_another_mistake_still_stops_it() {
    let folder = tempfile::tempdir().unwrap();
    let mut doc = open(folder.path(), "See @gone, the end.\n");
    let web = doc.export(&ExportFormat::Html).unwrap().remove(0);
    let web = String::from_utf8(web).unwrap();
    assert!(web.contains("See ??, the end."), "{web}");
    assert!(doc.pdf().is_ok());
    let mut doc = open(folder.path(), "See @gone and #missing.\n");
    let made = doc.compile(&Default::default());
    assert!(made.pages.is_none());
    let errors: Vec<_> = made.diagnostics.iter().map(|d| &d.message[..]).collect();
    assert_eq!(errors, ["unknown variable: missing"]);
}

#[test]
fn what_has_no_number_to_say_is_pointed_at_in_vain_too() {
    let folder = tempfile::tempdir().unwrap();
    let with = |head: &str| {
        format!("#set heading(numbering: \"1.\")\n\n{head} <h>\n\nSee @h, #link(<h>)[there].\n")
    };
    let mut doc = open(folder.path(), &with("= Head"));
    assert_eq!(pages(&mut doc).1, []);
    // A heading that became a paragraph can still be gone to.
    doc.set_source("main.typ", &with("Head")).unwrap();
    for _ in 0..2 {
        let (words, said) = pages(&mut doc);
        assert!(words.contains("See ??,  there ."), "{words}");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].message.contains("“h”, which has no number"));
    }
    doc.set_source("main.typ", &with("= Head")).unwrap();
    assert_eq!(pages(&mut doc).1, []);

    // Two of one name.
    let twice = with("= Head <h>\n\n= Again");
    doc.set_source("main.typ", &twice).unwrap();
    assert!(pages(&mut doc).1[0].message.contains("more than one thing"));

    // The page of something, until the pages have numbers.
    let page = "= Head <h>\n\nSee #ref(<h>, form: \"page\").\n";
    doc.set_source("main.typ", page).unwrap();
    let (words, said) = pages(&mut doc);
    assert!(words.contains("See ??."), "{words}");
    assert!(said[0].message.contains("pages have no numbers"));
    let numbered = format!("#set page(numbering: \"1\")\n\n{page}");
    doc.set_source("main.typ", &numbered).unwrap();
    let (words, said) = pages(&mut doc);
    assert!(words.contains("page\u{a0}1"), "{words}");
    assert_eq!(said, []);

    // One without a number, until a rule says what is said of it.
    let bare = "= Head <h>\n\nSee @h.\n";
    doc.set_source("main.typ", bare).unwrap();
    assert_eq!(pages(&mut doc).1.len(), 1);
    let rule = "#show ref: it => link(it.target, it.element.body)\n";
    doc.set_source("main.typ", &format!("{rule}{bare}"))
        .unwrap();
    let (words, said) = pages(&mut doc);
    assert!(words.contains("See  Head ."), "{words}");
    assert_eq!(said, []);
}
