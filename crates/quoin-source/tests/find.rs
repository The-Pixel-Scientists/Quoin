//! Find and replace over the document's own text.

use quoin_source::{Config, Document, EditError};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn finds_words_across_spaces_but_not_in_code() {
    let src = "= The Quick fox\n\nThe quick brown fox, #myfn(\"quick\") and $quick$.\n\n#footnote[a quick note]\n";
    let doc = open(src);
    let found: Vec<&str> = doc
        .find_text("quick", false)
        .into_iter()
        .map(|r| &src[r])
        .collect();
    assert_eq!(found, vec!["Quick", "quick", "quick"]);
    assert_eq!(doc.find_text("quick", true).len(), 2);
    assert_eq!(doc.find_text("quick brown", false).len(), 1);
    assert!(doc.find_text("", false).is_empty());
}

#[test]
fn replace_all_escapes_and_undoes() {
    let src = "Cost is 5 dollars, about 5 dollars.\n";
    let mut doc = open(src);
    let p = doc.replace_all("dollars", "*stars*", true).unwrap();
    let undo = doc.apply(&p).unwrap();
    assert_eq!(doc.error_count(), 0);
    assert_eq!(
        doc.find_text("*stars*", true).len(),
        0,
        "stars are escaped, so split runs"
    );
    let para = doc.blocks()[0].range.clone();
    assert_eq!(
        doc.plain_text(para).trim_end(),
        "Cost is 5 *stars*, about 5 *stars*."
    );
    doc.apply(&undo).unwrap();
    assert_eq!(doc.source(), src);
    assert_eq!(
        doc.replace_all("pounds", "x", true).unwrap_err(),
        EditError::OutOfBounds
    );
}

#[test]
fn counts_words_in_the_readers_text() {
    let src = "= A title\n\nOne *two* three, $x^2$ four.#footnote[Five six.]\n\n#let x = 1\n\n- seven\n  - eight\n";
    let c = open(src).counts();
    assert_eq!(c.words, 2 + 5 + 2 + 1 + 1);
    assert_eq!(c.blocks, 4);
    assert!(c.characters > 30);
}

#[test]
fn a_match_is_shown_with_the_words_around_it() {
    let around = |src: &str, n: usize| {
        let doc = open(src);
        let at = doc.find_text("port", false)[n].clone();
        assert_eq!(src[at.clone()].to_lowercase(), "port");
        doc.in_context(&[at]).remove(0)
    };
    let of = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(around("Before.\n\nPort towns", 0), of("", "Port", " towns"));
    assert_eq!(
        around("A \\#1 port and *port* wall.", 1),
        of("A #1 port and ", "port", " wall.")
    );
    let (before, _, after) = around("#table(columns: 2, [A port], [Ships])\n", 0);
    assert_eq!((before.trim(), after.trim()), ("A", "Ships"));
}
