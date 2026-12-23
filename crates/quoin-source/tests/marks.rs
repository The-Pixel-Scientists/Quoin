//! Underlined, lowered and raised words (#198), and bold and italic beside
//! them.

use quoin_source::{Config, Document, Dressing};

/// `source` once `mark` is pressed for `words`, which stay selected.
fn press(source: &str, words: &str, mark: Dressing) -> String {
    let mut doc = Document::open(source, Config::default());
    let at = source.find(words).unwrap();
    let (patch, selected) = doc.make_marked(at..at + words.len(), mark).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    assert_eq!(&doc.source()[selected.clone()], words, "{}", doc.source());
    // Pressed for the same words again, it goes back.
    let was = doc.source().to_string();
    let (patch, _) = doc.make_marked(selected, mark).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.plain_text(0..doc.source().len()), {
        let first = Document::open(source, Config::default());
        first.plain_text(0..source.len())
    });
    was
}

#[test]
fn each_goes_on_and_comes_off() {
    use Dressing::*;
    for (mark, on) in [
        (Underline, "One #underline[two] three.\n"),
        (Sub, "One #sub[two] three.\n"),
        (Super, "One #super[two] three.\n"),
        (Strong, "One *two* three.\n"),
    ] {
        assert_eq!(press("One two three.\n", "two", mark), on);
        assert_eq!(press(on, "two", mark), "One two three.\n");
    }
    assert_eq!(press("H2O\n", "2", Sub), "H#sub[2]O\n");
    // A bracket after a call would be more of it.
    let source = "x2(a) and\n";
    assert_eq!(press(source, "2", Super), "x#super[2];(a) and\n");
    assert_eq!(press("x#super[2];(a) and\n", "2", Super), source);
}

#[test]
fn it_comes_off_the_part_that_is_selected() {
    use Dressing::*;
    for (source, words, mark, off) in [
        (
            "#underline[one two three]\n",
            "two",
            Underline,
            "#underline[one ]two#underline[ three]\n",
        ),
        ("*one two*\n", "two", Strong, "#strong[one ]two\n"),
        ("*one two*\n", "one", Strong, "one#strong[ two]\n"),
        ("*_word_*\n", "word", Strong, "_word_\n"),
        ("_*word*_\n", "word", Strong, "_word_\n"),
        (
            "*a _b c d_ e*\n",
            "c",
            Strong,
            "#strong[a _b _]_c_#strong[_ d_ e]\n",
        ),
        (
            "#underline(offset: 2pt)[one two]\n",
            "two",
            Underline,
            "#underline(offset: 2pt)[one ]two\n",
        ),
    ] {
        assert_eq!(press(source, words, mark), off, "{source}");
    }
}

#[test]
fn lowered_words_are_raised_instead() {
    use Dressing::*;
    assert_eq!(press("x#sub[2] y\n", "2", Super), "x#super[2] y\n");
    // What is marked inside a longer stretch joins it.
    let mut doc = Document::open("One *two* three\n", Config::default());
    let (patch, _) = doc.make_marked(0..15, Strong).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "*One two three*\n");
}

#[test]
fn what_is_typed_next_has_it() {
    let doc = Document::open("H is\n", Config::default());
    let (patch, caret) = doc.insert_marked(1, "2", Dressing::Sub).unwrap();
    assert_eq!((&*patch.text, caret), ("#sub[2]", 7));
    let doc = Document::open("H#sub[2] is\n", Config::default());
    let (patch, caret) = doc.insert_unmarked(7, "(", Dressing::Sub).unwrap();
    assert_eq!((patch.range, &*patch.text, caret), (8..8, ";(", 10));
}
