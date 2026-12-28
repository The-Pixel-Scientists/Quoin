//! Find and replace over the document's own text.

use quoin_source::{Apart, Config, Document, EditError};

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
        2,
        "a star with a backslash is found as it is read"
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

/// `src` with every `query` replaced.
fn replaced(src: &str, query: &str, with: &str) -> String {
    let mut doc = open(src);
    let patch = doc.replace_all(query, with, false).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    doc.source().to_owned()
}

/// Words are found as they are read, not as the source writes them (#376).
#[test]
fn signs_with_a_backslash_and_words_partly_bold_are_found() {
    for (src, query, with, now) in [
        ("From 3\\-9 March.\n", "3-9", "4-9", "From 4\\-9 March.\n"),
        ("Is it h\\/v?\n", "h/v", "v", "Is it v?\n"),
        ("A\nport wall.\n", "a port", "Quay", "Quay wall.\n"),
        ("The *quick* fox.\n", "the quick", "A", "A fox.\n"),
        (
            "The *quick brown* fox.\n",
            "quick brown fox",
            "hen",
            "The *hen*.\n",
        ),
        (
            "The *quick brown* fox.\n",
            "brown fox",
            "hen",
            "The *quick hen*.\n",
        ),
        ("Un#emph[do]ne.\n", "undone", "Over", "Over.\n"),
        ("Say \"so\", crew's.\n", "“so”, crew’s", "no", "Say no.\n"),
    ] {
        assert_eq!(open(src).find_text(query, false).len(), 1, "{src}");
        assert_eq!(replaced(src, query, with), now);
    }
    // Two paragraphs, or words with a formula between them, are not one.
    for (src, query) in [("One\n\ntwo.\n", "one two"), ("One $x$two.\n", "one two")] {
        assert!(open(src).find_text(query, false).is_empty(), "{src}");
    }
    let doc = open("The *quick* brown fox.\n");
    let at = doc.find_text("quick brown", true);
    let (before, words, after) = doc.in_context(&at).remove(0);
    assert_eq!(
        (&*before, &*words, after.trim()),
        ("The ", "quick brown", "fox.")
    );
}

#[test]
fn counts_the_words_of_a_table_in_a_figure() {
    let src = "#figure(\n  table(\n    columns: 2,\n    [One two], [Three],\n  ),\n  caption: [Four five],\n)\n";
    assert_eq!(open(src).counts().words, 5);
}

#[test]
fn says_which_words_are_no_part_of_the_text() {
    // Issue #490.
    let src = "#title[The wall]\n\n= One *heading*#footnote[Not this.]\n\nFive words are in \
               here#footnote[A note of five words.]\\, or six.\n\n#figure(table(columns: 2, [a], \
               [b c#footnote[More]]), caption: [What it is])\n\n#table([x], [y])\n";
    let c = open(src).counts();
    assert_eq!(
        c.apart,
        Apart {
            headings: 4,
            notes: 8,
            tables: 8,
        }
    );
    assert_eq!(c.words, 4 + 8 + 8 + 7);
}
