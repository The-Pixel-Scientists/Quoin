// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sources written in the form, as styles print them (issue #280).

use quoin_compile::sources::{Kind, Name, Source, write_source};
use quoin_compile::{Compiler, ExportFormat, Location};

fn printed(style: &str, sources: &[Source]) -> String {
    let folder = tempfile::tempdir().unwrap();
    let mut bib = String::new();
    for (n, source) in sources.iter().enumerate() {
        bib = write_source(&bib, &format!("k{n}"), source).unwrap();
    }
    let main = format!("#bibliography(\"sources.bib\", full: true, style: \"{style}\")\n");
    std::fs::write(folder.path().join("main.typ"), main).unwrap();
    std::fs::write(folder.path().join("sources.bib"), bib).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let html = compiler.export(&ExportFormat::Html).unwrap().remove(0);
    let html = String::from_utf8(html).unwrap();
    let mut out = String::new();
    let body = &html[html.find("<body").unwrap()..];
    let mut inside = false;
    for c in body.replace("</li>", "\n").chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

#[test]
fn styles_print_what_the_form_was_told() {
    let who = |family: &str, given: &str| Name {
        family: family.into(),
        given: given.into(),
    };
    let sources = [
        Source {
            kind: Kind::Article,
            title: "How the BBC saw London".into(),
            authors: vec![who("Lovelace", "Ada"), who("van Gogh", "Vincent")],
            within: "Journal of Tides".into(),
            date: "2021".into(),
            volume: "12".into(),
            number: "3".into(),
            pages: "14-28".into(),
            doi: "10.1000/182".into(),
            ..Source::default()
        },
        Source {
            kind: Kind::Report,
            title: "Clean water".into(),
            authors: vec![who("World Health Organization", "")],
            publisher: "WHO Press".into(),
            number: "TR-7".into(),
            date: "2020".into(),
            url: "who.int/water".into(),
            ..Source::default()
        },
        Source {
            kind: Kind::Web,
            title: "Tide times".into(),
            authors: vec![who("Port of Dover", "")],
            within: "Dover Today".into(),
            date: "3 May 2019".into(),
            url: "https://dover.uk/tides".into(),
            read: "4 May 2021".into(),
            ..Source::default()
        },
        Source {
            kind: Kind::Chapter,
            title: "Cranes".into(),
            authors: vec![who("Smith", "Jo")],
            editors: vec![who("Jones", "Ann")],
            within: "Harbours".into(),
            publisher: "Penguin".into(),
            date: "2018".into(),
            pages: "1-9".into(),
            ..Source::default()
        },
        Source {
            kind: Kind::Book,
            title: "Sea walls".into(),
            authors: vec![who("Brown", "Al")],
            publisher: "Faber".into(),
            edition: "2nd".into(),
            date: "2017".into(),
            ..Source::default()
        },
        Source {
            kind: Kind::Other,
            title: "A talk".into(),
            authors: vec![who("Green", "Bo")],
            publisher: "University of Kent".into(),
            date: "May 2016".into(),
            ..Source::default()
        },
    ];
    let apa = printed("apa", &sources);
    for line in [
        "Brown, A. (2017). Sea walls (2nd ed.). Faber.",
        "Green, B. (2016, May). A talk. University of Kent.",
        "Lovelace, A., &amp; van Gogh, V. (2021). How the BBC saw London. Journal of Tides, 12(3), 14–28. https://doi.org/10.1000/182",
        "Port of Dover. (2019, May 3). Tide times. Dover Today. https://dover.uk/tides",
        "Smith, J. (2018). Cranes. In A. Jones (Ed.), Harbours (pp. 1–9). Penguin.",
        "World Health Organization. (2020). Clean water (No. TR-7). WHO Press. https://who.int/water",
    ] {
        assert!(apa.contains(line), "{line}\n{apa}");
    }
    // A style that has titles in capitals can put them in.
    let mla = printed("mla", &sources);
    assert!(
        mla.contains("Sea Walls.") && mla.contains("“How the BBC Saw London.”"),
        "{mla}"
    );
}
