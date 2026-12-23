//! Pasting words that keep their formatting (issue #206).

use quoin_source::{Config, Document, EditError, Patch};

type Paste = fn(&Document, usize, &str) -> Result<(Patch, usize), EditError>;

/// Pastes at the `|` in `src`, answering the text with `|` at the cursor.
fn pasted(src: &str, markup: &str, how: Paste) -> Result<String, EditError> {
    let at = src.find('|').unwrap();
    let mut doc = Document::open(src.replace('|', ""), Config::default());
    let (patch, caret) = how(&doc, at, markup)?;
    doc.apply(&patch)?;
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    Ok(out)
}

fn items(doc: &Document, at: usize, markup: &str) -> Result<(Patch, usize), EditError> {
    let all: Vec<String> = markup.split('/').map(str::to_string).collect();
    doc.paste_items(at, &all)
}

#[test]
fn words_go_in_among_words() {
    for (src, markup, made) in [
        ("A | day.\n", "*fine*", "A *fine*| day.\n"),
        (
            "A |.\n",
            "#link(\"https://a.org\")[b]",
            "A #link(\"https://a.org\")[b]|.\n",
        ),
        ("A |(b).\n", "#super[2]", "A #super[2]|;(b).\n"),
        ("= A |\n\nB.\n", "_new_ day", "= A _new_ day|\n\nB.\n"),
        ("- A |\n- B\n", "*new*", "- A *new*|\n- B\n"),
        ("A.\n\n|\n\nB.\n", "*new*", "A.\n\n*new*|\n\nB.\n"),
        ("|", "*new*", "*new*|"),
    ] {
        assert_eq!(
            pasted(src, markup, Document::paste_words).as_deref(),
            Ok(made),
            "{src}"
        );
    }
    // `*` between letters is only a character, and in bold it would end it.
    for (src, markup) in [
        ("un|able\n", "*do*"),
        ("*a | b*\n", "*new*"),
        ("#let x| = 1\n", "*a*"),
    ] {
        assert!(pasted(src, markup, Document::paste_words).is_err(), "{src}");
    }
}

#[test]
fn items_go_on_from_the_one_the_cursor_is_in() {
    assert_eq!(
        pasted("- A\n  - B|\n- C\n", " *b*/c", items).as_deref(),
        Ok("- A\n  - B *b*\n  - c|\n- C\n")
    );
    assert_eq!(
        pasted("+ |\n", "a/_b_", items).as_deref(),
        Ok("+ a\n+ _b_|\n")
    );
    assert!(pasted("A|\n", "a/b", items).is_err());
}

#[test]
fn blocks_go_where_the_words_split() {
    let two = "== New\n\n- *a*\n- b";
    for (src, made) in [
        ("One |two.\n", "One\n\n== New\n\n- *a*\n- b|\n\ntwo.\n"),
        ("One.|\n", "One.\n\n== New\n\n- *a*\n- b|\n"),
        (
            "= One|\n\nTwo.\n",
            "= One\n\n== New\n\n- *a*\n- b|\n\nTwo.\n",
        ),
        ("|", "== New\n\n- *a*\n- b|"),
    ] {
        assert_eq!(
            pasted(src, two, Document::paste_written).as_deref(),
            Ok(made),
            "{src}"
        );
    }
    for src in ["= O|ne\n", "- a|\n", "#table(columns: 1, [a|])\n"] {
        assert!(pasted(src, two, Document::paste_written).is_err(), "{src}");
    }
}
