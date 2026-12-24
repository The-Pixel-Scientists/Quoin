// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document's comments in its PDF (issue #287).

use std::path::Path;

use hayro_syntax::Pdf;
use hayro_syntax::object::{Array, Dict, Name, Number, String as Text};
use quoin_compile::{Compiler, ExportFormat, Location, Remark, Said};

// With no date, two exports a second apart are the same.
const WORDS: &str = "#set document(date: none)\n#set page(width: 300pt, height: 200pt, margin: 40pt, header: context { let h = query(heading); if h.len() > 0 { h.last().body } })\n#outline()\n#pagebreak()\n\n= The old harbour\n\nThe quay was built in 1820,#footnote[See the deeds.] and *mended* twice.\n\n#lorem(12) Then a remark goes over the end of a page, #lorem(60) as it is long.\n\n#link(\"https://example.org\")[A link], and #rotate(90deg)[turned].\n";

fn folder(text: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    folder
}

fn pdf(folder: &Path, remarks: &[Remark]) -> Vec<u8> {
    let mut compiler = Compiler::open(&Location::find(folder).unwrap()).unwrap();
    let format = ExportFormat::Pdf { standard: None };
    compiler
        .export_remarked(&format, remarks)
        .unwrap()
        .remove(0)
}

fn said(author: &str, text: &str) -> Said {
    Said {
        author: author.into(),
        at: "2026-12-24T10:02:33.123Z".into(),
        text: text.into(),
    }
}

/// A comment on the words from `from` to the end of `to`.
fn on(text: &str, from: &str, to: &str, messages: Vec<Said>) -> Remark {
    let start = text.find(from).unwrap();
    let end = start + text[start..].find(to).unwrap() + to.len();
    Remark {
        file: "main.typ".into(),
        at: Some((start, end)),
        quote: text[start..end].into(),
        resolved: false,
        messages,
    }
}

/// What a reader has of one comment.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    page: usize,
    kind: String,
    rect: Vec<f64>,
    quads: usize,
    author: String,
    text: String,
    date: String,
    /// The text of the one it answers.
    answers: Option<String>,
    state: Option<String>,
}

fn words(dict: &Dict, key: &str) -> String {
    let Some(text) = dict.get::<Text>(key) else {
        return String::new();
    };
    let bytes = text.as_bytes();
    match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(rest) => {
            let units = rest.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
            String::from_utf16(&units.collect::<Vec<_>>()).unwrap()
        }
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The comments in a file, whose list of objects has to be right.
fn shown(file: &[u8]) -> Vec<Shown> {
    for (at, list) in lists(file) {
        for (id, offset) in list {
            let object = format!("{id} 0 obj");
            assert!(
                file[offset..].starts_with(object.as_bytes()),
                "{id} in the list at {at}"
            );
        }
    }
    let read = Pdf::new(file.to_vec()).unwrap();
    let mut out = Vec::new();
    for (page, p) in read.pages().iter().enumerate() {
        let all = p.raw().get::<Array>("Annots");
        for note in all.iter().flat_map(|a| a.iter::<Dict>()) {
            let name = |key: &str| note.get::<Name>(key).map(|n| n.as_str().to_string());
            let kind = name("Subtype").unwrap();
            if kind == "Link" {
                continue;
            }
            let numbers = |key: &str| -> Vec<f64> {
                let all = note.get::<Array>(key);
                all.iter()
                    .flat_map(|a| a.iter::<Number>())
                    .map(|n| n.as_f64())
                    .collect()
            };
            assert_eq!(
                note.get_ref("P"),
                p.raw().obj_id().map(Into::into),
                "{note:?}"
            );
            out.push(Shown {
                page,
                kind,
                rect: numbers("Rect"),
                quads: numbers("QuadPoints").len() / 8,
                author: words(&note, "T"),
                text: words(&note, "Contents"),
                date: words(&note, "M"),
                answers: note.get::<Dict>("IRT").map(|of| words(&of, "Contents")),
                state: note.contains_key("State").then(|| words(&note, "State")),
            });
        }
    }
    out
}

/// Every list of objects in `file`, from the last back to the first.
fn lists(file: &[u8]) -> Vec<(usize, Vec<(usize, usize)>)> {
    let text = String::from_utf8_lossy(file);
    let last = text.rfind("startxref").unwrap();
    let mut at = text[last + 9..]
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok());
    let mut out = Vec::new();
    while let Some(from) = at.take() {
        let rest = String::from_utf8_lossy(&file[from..]).into_owned();
        let (list, after) = rest
            .strip_prefix("xref")
            .unwrap()
            .split_once("trailer")
            .unwrap();
        let mut lines = list.trim().lines();
        let mut found = Vec::new();
        while let Some(head) = lines.next() {
            let (first, count) = head.trim().split_once(' ').unwrap();
            let first: usize = first.parse().unwrap();
            for (n, line) in lines.by_ref().take(count.parse().unwrap()).enumerate() {
                if line.contains(" n") {
                    found.push((first + n, line[..10].parse().unwrap()));
                }
            }
        }
        out.push((from, found));
        let (after, _) = after.split_once("startxref").unwrap();
        at = after.split_once("/Prev ").and_then(|(_, n)| {
            let digits: String = n.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        });
    }
    out
}

#[test]
fn comments_are_on_their_words() {
    let folder = folder(WORDS);
    let plain = pdf(folder.path(), &[]);
    assert_eq!(shown(&plain), []);
    let mut settled = on(
        WORDS,
        "built in",
        "twice",
        vec![
            said("Priya", "Is “1820” right? 日本"),
            said("Sam", "Yes.\n(See the deeds.)"),
        ],
    );
    settled.resolved = true;
    let lost = Remark {
        at: None,
        quote: "words\nthat went".into(),
        ..on(WORDS, "The", "old", vec![said("", "Where?")])
    };
    let remarks = [
        on(
            WORDS,
            "old harbour",
            "old harbour",
            vec![said("Priya", "Which?")],
        ),
        settled,
        on(WORDS, "deeds", "deeds", vec![said("Priya", "In the note")]),
        on(WORDS, "Then a", "is long.", vec![said("Ada", "Long")]),
        on(WORDS, "turned", "turned", vec![said("Ada", "On its side")]),
        lost,
    ];
    let file = pdf(folder.path(), &remarks);
    // Nothing Typst wrote has changed, so the pages are as they were.
    assert!(file.starts_with(&plain));
    let all = shown(&file);
    let one = |text: &str| all.iter().find(|s| s.text == text).unwrap().clone();

    // The heading in the writing, not in the contents or at the top of a page.
    let which = one("Which?");
    assert_eq!(
        (which.page, which.kind.as_str(), which.quads),
        (1, "Highlight", 1)
    );
    assert!(which.rect[3] < 165.0 && which.rect[1] > 135.0, "{which:?}");
    assert_eq!(
        (which.author.as_str(), which.date.as_str()),
        ("Priya", "D:20261224100233Z")
    );

    let right = one("Is “1820” right? 日本");
    assert!(right.quads > 1 && right.page == 1, "{right:?}");
    let yes = one("Yes.\n(See the deeds.)");
    assert_eq!(
        (yes.author.as_str(), yes.answers.as_deref()),
        ("Sam", Some("Is “1820” right? 日本"))
    );
    let done = one("Settled");
    assert_eq!(
        (done.state.as_deref(), done.answers),
        (Some("Completed"), yes.answers)
    );

    // Notes are at the foot of the page.
    assert!(one("In the note").rect[3] < 60.0);
    // Over two pages there is one on each, the later part of the first.
    let long = one("Long");
    let rest: Vec<_> = all
        .iter()
        .filter(|s| s.answers.as_deref() == Some("Long"))
        .collect();
    assert!(
        !rest.is_empty() && rest[0].page == long.page + 1,
        "{long:?} {rest:?}"
    );
    assert_eq!(rest[0].kind, "Highlight");

    let turned = one("On its side").rect;
    assert!(turned[3] - turned[1] > turned[2] - turned[0], "{turned:?}");

    let lost = one("On words that are not in this file: “words that went”\nWhere?");
    assert_eq!(
        (lost.page, lost.kind.as_str(), lost.author.as_str()),
        (0, "Text", "Someone")
    );
    assert!(lost.rect[1] > 160.0, "{lost:?}");
}

#[test]
fn a_page_with_a_trimmed_edge_has_them_in_the_right_place() {
    let text = "#set page(width: 300pt, height: 200pt, margin: 40pt)\nWords here.";
    let bled = text.replacen("margin", "bleed: 10pt, margin", 1);
    let place = |text: &str| {
        let folder = folder(text);
        let remark = on(text, "Words", "Words", vec![said("Ada", "Here")]);
        shown(&pdf(folder.path(), &[remark])).remove(0).rect
    };
    let (plain, bled) = (place(text), place(&bled));
    for (a, b) in plain.iter().zip(&bled) {
        assert!((b - a - 10.0).abs() < 0.1, "{plain:?} {bled:?}");
    }
}

#[test]
fn a_letter_from_another_font_is_not_part_of_every_comment() {
    // The text font has no such letter, so it is drawn on its own.
    let text = "#set page(width: 300pt, height: 200pt, margin: 40pt)\nTurn the valve 𝔄 then wait.";
    let folder = folder(text);
    let remarks = [
        on(text, "valve", "valve", vec![said("Ada", "Which?")]),
        on(text, "𝔄", "𝔄", vec![said("Ada", "Letter")]),
        on(text, "valve", "then", vec![said("Ada", "All")]),
    ];
    let quads: Vec<usize> = shown(&pdf(folder.path(), &remarks))
        .iter()
        .map(|s| s.quads)
        .collect();
    assert_eq!(quads, [1, 1, 3]);
}

#[test]
fn a_comment_goes_on_after_its_heading_is_repeated_at_the_top_of_a_page() {
    let text = "#set page(width: 300pt, height: 200pt, margin: 40pt, header: context query(heading).last().body)\n= The harbour\n\n#lorem(20)\n\nIt was built#footnote[Twice, in fact.] in stages.\n\n#lorem(40)\n\nThe last words are here.\n";
    let folder = folder(text);
    let remark = on(
        text,
        "The harbour",
        "words are",
        vec![said("Ada", "All of it")],
    );
    let all = shown(&pdf(folder.path(), &[remark]));
    let pages: Vec<usize> = all.iter().map(|s| s.page).collect();
    assert_eq!(pages, [0, 1], "{all:?}");
    // The heading is highlighted where it is written, and the note at the foot.
    assert!(all[0].rect[3] < 165.0 && all[0].rect[1] < 60.0, "{all:?}");
}

#[test]
fn a_comment_over_two_headings_is_in_the_writing_and_not_in_the_contents() {
    let text = "#set page(width: 300pt, height: 200pt, margin: 40pt)\n#outline()\n#pagebreak()\n= Harbour\n\nIt was built.\n\n= Quay\n\nSo was this.\n";
    let folder = folder(text);
    let remark = on(text, "Harbour", "So was", vec![said("Ada", "All")]);
    let all = shown(&pdf(folder.path(), &[remark]));
    let places: Vec<(usize, usize)> = all.iter().map(|s| (s.page, s.quads)).collect();
    assert_eq!(places, [(1, 4)]);
}

#[test]
fn a_standard_has_no_comments() {
    let folder =
        folder("#set document(title: \"T\", date: datetime(year: 2026, month: 1, day: 1))\nWords.");
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let text = std::fs::read_to_string(folder.path().join("main.typ")).unwrap();
    let remark = on(&text, "Words", "Words", vec![said("Ada", "Here")]);
    let standard = Some(quoin_compile::PdfKind::A2b);
    let made = compiler.export_remarked(&ExportFormat::Pdf { standard }, &[remark]);
    let made = made.unwrap().remove(0);
    assert_eq!(shown(&made), []);
}
