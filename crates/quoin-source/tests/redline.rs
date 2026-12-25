use std::collections::HashSet;

use quoin_source::{Config, Did, Document, Redline, What, redline};

fn compare(old: &str, new: &str) -> Redline {
    let out = redline(old, new, &HashSet::new());
    let errors = |t: &str| Document::open(t, Config::default()).error_count();
    assert_eq!(errors(&out.source), errors(new), "{}", out.source);
    out
}

/// The redline's source below the two definitions, with the marks written
/// short: `{+added+}` and `{-removed-}`.
fn marked(old: &str, new: &str) -> String {
    let out = compare(old, new).source;
    let body = out.splitn(3, '\n').nth(2).unwrap();
    body.replace("#quoin-added[", "{+")
        .replace("];", "+}")
        .replace("#quoin-removed(\"", "{-")
        .replace("\");", "-}")
}

#[test]
fn one_word_changes() {
    assert_eq!(
        marked(
            "Each tree cost three pounds.",
            "Each tree cost four pounds."
        ),
        "Each tree cost {-three-}{+four+} pounds."
    );
    assert_eq!(marked("One two.", "One two three."), "One two {+three+}.");
    assert_eq!(
        marked("One, two, three.", "One, three."),
        "One, {-two, -}three."
    );
    assert_eq!(marked("Same.", "Same."), "Same.");
}

#[test]
fn headings_and_items_keep_their_markers() {
    assert_eq!(
        marked(
            "= Costs <c>\n\n- one\n- two\n",
            "= All costs <c>\n\n- one\n- new\n- two\n"
        ),
        "= {-Costs-}{+All costs+} <c>\n\n- one\n- {+new+}\n- two\n"
    );
    assert_eq!(
        marked("+ one\n+ gone\n+ two\n", "+ one\n+ two\n"),
        "+ one#linebreak();{-gone-}\n+ two\n"
    );
}

#[test]
fn whole_paragraphs_come_and_go() {
    let out = marked(
        "First.\n\nOld words here.\n\nLast.",
        "First.\n\nLast.\n\nQuite new.",
    );
    assert_eq!(
        out,
        "First.\n\n{-Old words here.-}\n\nLast.\n\n{+Quite new.+}"
    );
    assert_eq!(marked("Gone.\n\nStays.", "Stays."), "{-Gone.-}\n\nStays.");
    assert_eq!(marked("Gone.", ""), "{-Gone.-}");
    assert_eq!(marked("", "New."), "{+New.+}");
}

#[test]
fn calls_are_looked_into() {
    assert_eq!(
        marked(
            "#table(columns: 2, [Trees], [12], [Cost], [3])",
            "#table(columns: 2, [Trees], [14], [Cost], [3], [Land], [1])",
        ),
        "#table(columns: 2, [Trees], [{-12-}{+14+}], [Cost], [3], [{+Land+}], [{+1+}])"
    );
    assert_eq!(
        marked(
            "See#footnote[An old note.] this.",
            "See#footnote[A new note.] this."
        ),
        "See#footnote[{-An old-}{+A new+} note.] this."
    );
    assert_eq!(
        marked("See#footnote[A note.] this.", "See this."),
        "See{- (A note.)-} this."
    );
    assert_eq!(
        marked("A *bold* word.", "A *brave* word."),
        "A *{-bold-}{+brave+}* word."
    );
    assert_eq!(
        marked(
            "#note[\n  One.\n\n  Two.\n]",
            "#note[\n  One.\n\n  Three.\n]"
        ),
        "#note[\n  One.\n\n{-Two.-}\n\n  {+Three.+}\n]"
    );
}

#[test]
fn labels_stay_with_what_they_name() {
    assert_eq!(
        marked("Text.", "Text.\n\n#figure([New]) <fig-a>\n\nAs in @fig-a."),
        "Text.\n\n{+#figure([New]) <fig-a>+}\n\n{+As in @fig-a.+}"
    );
    // Only the name has changed, which nobody can see.
    let out = compare("$ x $ <a>", "$ x $ <b>");
    assert!(!out.source.contains("#quoin-added["), "{}", out.source);
}

#[test]
fn text_that_looks_like_markup_stays_text() {
    assert_eq!(marked("Sum: a", "Sum: a = b"), "Sum: a {+#none;= b+}");
    assert_eq!(
        marked("Say \\\"it\\\" \\\\ now", "Say now"),
        "Say {-\\\"it\\\" \\\\ -}now"
    );
    let out = marked("One.", "One. // a remark\nTwo.");
    assert!(out.contains("// a remark\n"), "{out}");
}

#[test]
fn settings_are_listed_and_not_drawn() {
    let out = compare(
        "#set page(paper: \"a4\")\n\nText.",
        "#set page(paper: \"a5\")\n\nText.\n\n#let x = 1\n",
    );
    assert_eq!(out.changes.len(), 2);
    assert!(out.changes.iter().all(|c| c.what == What::Code && !c.drawn));
    assert_eq!(out.changes[0].did, Did::Changed);
    assert_eq!(out.changes[1].did, Did::Added);
    assert!(!out.source.contains("#quoin-added["));
}

#[test]
fn the_list_says_what_happened_and_where() {
    let out = compare(
        "= A\n\nTen trees.\n\n#image(\"a.png\")",
        "= A\n\nTwo trees.\n\n#image(\"b.png\")",
    );
    let texts: Vec<_> = out.changes[0]
        .parts
        .iter()
        .map(|p| (p.did, p.text.as_str()))
        .collect();
    assert_eq!(
        texts,
        [
            (Did::Removed, "Ten"),
            (Did::Added, "Two"),
            (Did::Kept, " trees.")
        ]
    );
    assert!(out.source[out.changes[0].range.clone()].starts_with("#quoin-removed(\"Ten\")"));
    assert_eq!(out.changes[1].what, What::Picture);
    assert!(out.changes[1].parts[1].text.contains("b.png"));
    // Only spacing: not a change to anyone reading.
    assert!(
        compare("One two\nthree.", "One two three.")
            .changes
            .is_empty()
    );
}

#[test]
fn a_change_can_be_left_off_the_pages() {
    let out = redline("A one.\n\nB two.", "A 1.\n\nB 2.", &HashSet::from([0]));
    assert!(!out.changes[0].drawn && out.changes[1].drawn);
    assert!(
        out.source.contains("\nA 1.\n\nB #quoin-removed"),
        "{}",
        out.source
    );
}

#[test]
fn a_tick_is_a_change() {
    assert_eq!(
        marked("- ☐ Buy milk\n- ☐ b\n", "- ☑ Buy oat milk\n- ☐ b\n"),
        "- {-☐-}{+☑+} Buy {+oat+} milk\n- ☐ b\n"
    );
}
