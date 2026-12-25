// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline, and moving a heading with all that is under it (issue #351).

use quoin_source::{BlockKind, Config, Document, EditError, Place};

fn head(doc: &Document, words: &str) -> usize {
    let is = |b: &quoin_source::Block| {
        matches!(b.kind, BlockKind::Heading(_))
            && doc.source()[b.range.clone()]
                .trim_start_matches(['=', ' '])
                .starts_with(words)
    };
    doc.blocks().iter().position(is).expect(words)
}

/// Moves the section of the heading that starts with `words`, and answers
/// the source with `|` before that heading.
fn to(source: &str, words: &str, place: impl Fn(&Document) -> Place) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let block = head(&doc, words);
    let start = doc.blocks()[block].range.start;
    let (patch, by) = doc.move_section(block, place(&doc))?;
    let back = doc.apply_locked(&patch)?;
    let mut text = doc.source().to_string();
    doc.apply_locked(&back)?;
    assert_eq!(doc.source(), source);
    text.insert(start.checked_add_signed(by).unwrap(), '|');
    Ok(text)
}

fn up(source: &str, words: &str) -> Result<String, EditError> {
    to(source, words, |_| Place::Up)
}

fn down(source: &str, words: &str) -> Result<String, EditError> {
    to(source, words, |_| Place::Down)
}

const REPORT: &str =
    "Before.\n\n= A\n\na\n\n== A1\n\na1\n\n== A2\n\na2\n\n= B\n\nb\n\n== B1\n\nb1\n";

#[test]
fn the_outline_lists_headings_as_they_read() {
    let doc = Document::open(
        "= A *big* one <a>\n\n#figure(table[= In a cell], caption: [T])\n\n==\n\n== Two `x`\n",
        Config::default(),
    );
    let all = doc.sections(&doc.counted());
    let all: Vec<_> = all
        .iter()
        .map(|s| (s.level, s.text.as_str(), s.nth))
        .collect();
    assert_eq!(all, [(1, "A big one", 0), (2, "Two x", 3)]);
}

#[test]
fn a_section_goes_past_the_one_beside_it_with_all_that_is_in_it() {
    let swapped = "Before.\n\n|= B\n\nb\n\n== B1\n\nb1\n\n= A\n\na\n\n== A1\n\na1\n\n== A2\n\na2\n";
    assert_eq!(up(REPORT, "B").unwrap(), swapped);
    let swapped = swapped.replace('|', "").replace("= A\n", "|= A\n");
    assert_eq!(down(REPORT, "A").unwrap(), swapped);
    assert_eq!(
        up(REPORT, "A2").unwrap(),
        REPORT.replace("== A1\n\na1\n\n== A2\n\na2", "|== A2\n\na2\n\n== A1\n\na1")
    );
}

#[test]
fn a_smaller_section_goes_out_of_its_own_and_into_the_next() {
    assert_eq!(
        up(REPORT, "B1").unwrap(),
        "Before.\n\n= A\n\na\n\n== A1\n\na1\n\n== A2\n\na2\n\n|== B1\n\nb1\n\n= B\n\nb\n"
    );
    assert_eq!(
        down(REPORT, "A2").unwrap(),
        "Before.\n\n= A\n\na\n\n== A1\n\na1\n\n= B\n\nb\n\n|== A2\n\na2\n\n== B1\n\nb1\n"
    );
    // With nothing to go past, or no section to be in, it stays.
    for (way, words) in [
        (Place::Up, "A"),
        (Place::Up, "A1"),
        (Place::Down, "B"),
        (Place::Down, "B1"),
    ] {
        assert_eq!(
            to(REPORT, words, |_| way),
            Err(EditError::NoNeighbour),
            "{words}"
        );
    }
}

#[test]
fn a_section_goes_before_any_heading_or_to_the_end() {
    assert_eq!(
        to(REPORT, "B1", |d| Place::Before(head(d, "A1"))).unwrap(),
        "Before.\n\n= A\n\na\n\n|== B1\n\nb1\n\n== A1\n\na1\n\n== A2\n\na2\n\n= B\n\nb\n"
    );
    assert_eq!(
        to(REPORT, "A1", |_| Place::End).unwrap(),
        "Before.\n\n= A\n\na\n\n== A2\n\na2\n\n= B\n\nb\n\n== B1\n\nb1\n\n|== A1\n\na1\n"
    );
    // Where it is already, and into itself.
    for (words, by) in [("A1", "A1"), ("A1", "A2"), ("A", "A2"), ("A", "B")] {
        let made = to(REPORT, words, |d| Place::Before(head(d, by)));
        assert_eq!(made, Err(EditError::NoNeighbour), "{words} {by}");
    }
}

#[test]
fn what_is_between_sections_stays_between_them() {
    let chapters = "= A\n\na\n\n#pagebreak()\n\n= B\n\nb\n\n#pagebreak()\n\n= C\n\nc\n";
    let made = "= A\n\na\n\n#pagebreak()\n\n|= C\n\nc\n\n#pagebreak()\n\n= B\n\nb\n";
    assert_eq!(up(chapters, "C").unwrap(), made);
    assert_eq!(
        to(chapters, "A", |_| Place::End).unwrap(),
        "= B\n\nb\n\n#pagebreak()\n\n= C\n\nc\n\n#pagebreak()\n\n|= A\n\na\n"
    );
    let end = "= A\n\na\n\n= B\n\nb\n\n#bibliography(\"w.bib\")\n";
    assert_eq!(
        down(end, "A").unwrap(),
        "= B\n\nb\n\n|= A\n\na\n\n#bibliography(\"w.bib\")\n"
    );
    let appendix =
        "#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n";
    let lettered = format!("= A\n\na\n\n{appendix}\n= B\n\nb\n");
    assert_eq!(
        down(&lettered, "A").unwrap(),
        format!("= B\n\nb\n\n{appendix}\n|= A\n\na\n")
    );
    let slots = "#slot(\"one\")\n\n= A\n\na\n\n#slot(\"two\")\n\n= B\n\nb\n\n= C\n\nc\n";
    assert_eq!(down(slots, "A"), Err(EditError::NoNeighbour));
    assert_eq!(up(slots, "B"), Err(EditError::NoNeighbour));
    assert_eq!(
        up(slots, "C").unwrap(),
        "#slot(\"one\")\n\n= A\n\na\n\n#slot(\"two\")\n\n|= C\n\nc\n\n= B\n\nb\n"
    );
}

#[test]
fn a_section_goes_in_and_out_with_all_its_headings() {
    let go = |source: &str, words: &str, place| to(source, words, move |_| place);
    let made = go(REPORT, "B", Place::In).unwrap();
    assert_eq!(
        made,
        REPORT
            .replace("\n= B\n", "\n|== B\n")
            .replace("== B1", "=== B1")
    );
    let back = go(&made.replace('|', ""), "B", Place::Out).unwrap();
    assert_eq!(back.replace('|', ""), REPORT);
    // Alone, without those beside it.
    assert_eq!(
        go(REPORT, "A1", Place::Out).unwrap(),
        REPORT.replace("== A1", "|= A1")
    );
    // A level would be skipped, or there is none above.
    for (words, place) in [
        ("A", Place::In),
        ("A1", Place::In),
        ("A", Place::Out),
        ("B", Place::Out),
    ] {
        let refused = go(REPORT, words, place);
        assert_eq!(refused, Err(EditError::BadLevel), "{words}");
    }
    let deep = "= A\n\n= B\n\n====== C\n";
    assert_eq!(go(deep, "B", Place::In), Err(EditError::BadLevel));
}

#[test]
fn pages_on_their_side_stay_with_their_section() {
    let on = "#set page(flipped: true)";
    let off = "#set page(flipped: false)";
    let wide = format!("Before.\n\n= A\n\na\n\n{on}\n\n= B\n\nb\n\n{off}\n\n= C\n\nc\n");
    assert_eq!(
        up(&wide, "B").unwrap(),
        format!("Before.\n\n{on}\n\n|= B\n\nb\n\n{off}\n\n= A\n\na\n\n= C\n\nc\n")
    );
    assert_eq!(
        up(&wide, "C").unwrap(),
        format!("Before.\n\n= A\n\na\n\n|= C\n\nc\n\n{on}\n\n= B\n\nb\n\n{off}\n")
    );
    let inside = format!("= A\n\na\n\n{on}\n\nwide\n\n{off}\n\n= B\n\nb\n");
    assert_eq!(
        down(&inside, "A").unwrap(),
        format!("= B\n\nb\n\n|= A\n\na\n\n{on}\n\nwide\n\n{off}\n")
    );
    // Two on their side: neither can go without the other.
    let two = format!("= A\n\na\n\n{on}\n\n= B\n\nb\n\n= C\n\nc\n\n{off}\n\n= D\n\nd\n");
    assert_eq!(up(&two, "B"), Err(EditError::Locked));
    assert!(up(&two, "C").is_ok());
}

#[test]
fn a_section_does_not_go_above_the_names_it_may_use() {
    for names in ["#let x = [a]", "#import \"own.typ\": x"] {
        let between = format!("= A\n\na\n\n{names}\n\n= B\n\nTwo #x.\n");
        assert_eq!(up(&between, "B"), Err(EditError::Locked));
        assert_eq!(down(&between, "A"), Err(EditError::Locked));
        let within = format!("= A\n\na\n\n{names}\n\nb\n\n= B\n\nTwo #x.\n");
        assert_eq!(up(&within, "B"), Err(EditError::Locked));
        // Below them all, any two change places.
        let after = format!("{names}\n\n= A\n\na\n\n= B\n\nTwo #x.\n");
        assert!(up(&after, "B").is_ok());
        assert!(down(&after, "A").is_ok());
    }
}

#[test]
fn a_section_with_settings_in_it_stays() {
    let own = "= A\n\na\n\n#set text(fill: red)\n\nred\n\n= B\n\nb\n";
    assert_eq!(down(own, "A"), Err(EditError::Locked));
    // A comment over a heading goes with it.
    assert_eq!(
        up("= A\n\na\n\n// Check this.\n= B\n\nb\n", "B").unwrap(),
        "// Check this.\n|= B\n\nb\n\n= A\n\na\n"
    );
}
