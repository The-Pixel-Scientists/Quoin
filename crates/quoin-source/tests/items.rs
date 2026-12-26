//! Numbered items with a name, and lists that count under their heading
//! (issue #414).

use quoin_source::{CLAUSES, Config, Document, EditError, ITEMS, Patch};

fn doc(source: &str) -> Document {
    Document::open(source, Config::default())
}

fn after(source: &str, edit: impl Fn(&Document) -> Result<Patch, EditError>) -> String {
    let mut d = doc(source);
    let patch = edit(&d).unwrap();
    d.apply_locked(&patch).unwrap();
    d.source().to_string()
}

fn numbers(source: &str) -> Vec<String> {
    let d = doc(source);
    let all = d.item_numbers(&d.counted());
    let said = |under: Option<usize>| under.map_or(String::new(), |n| format!("{n}:"));
    all.iter()
        .map(|n| format!("{}{}", said(n.under), n.text))
        .collect()
}

#[test]
fn items_have_the_numbers_of_those_around_them() {
    assert_eq!(
        numbers("+ One\n+ Two\n  + In\n  - Dot\n    + Deep\n5. Five\n+ Six\n\nWords\n\n+ New\n"),
        ["1", "2", "2.1", "2.1", "5", "6", "1"]
    );
    let lettered = "#set enum(numbering: \"(1.a.i)\")\n\n+ One\n  + In\n    + Deep\n    + Deep\n  + In\n28. Far\n";
    assert_eq!(
        numbers(lettered),
        ["(1)", "(1)(a)", "(1)(a)(i)", "(1)(a)(ii)", "(1)(b)", "(28)"]
    );
    let clauses = format!(
        "+ Zero\n\n#set enum(full: true, numbering: {CLAUSES})\n\n+ None\n\n= One\n+ First\n  + In\n    + Deep\n= Two\n+ Again\n"
    );
    assert_eq!(
        numbers(&clauses),
        ["1", "0:1", "1:1", "1:1(a)", "1:1(a)(i)", "2:1"]
    );
}

#[test]
fn an_item_takes_a_name_after_its_words() {
    for (source, block, made) in [
        ("+ One\n+ Two\n", 0, "+ One <x>\n+ Two\n"),
        ("+ One\n  + In *bold*\n", 2, "+ One\n  + In *bold* <x>\n"),
        ("+ One.#footnote[Why]\n", 0, "+ One.<x>#footnote[Why]\n"),
        ("+ Say \"yes\"", 0, "+ Say \"yes\" <x>"),
        (
            "+ One\n\n  More of it\n+ Two\n",
            0,
            "+ One <x>\n\n  More of it\n+ Two\n",
        ),
    ] {
        assert_eq!(after(source, |d| d.add_label(block, None, "x")), made);
        let named = doc(made);
        let target = named.targets().remove(0);
        assert_eq!((target.kind, target.name.as_str()), ("item", "x"), "{made}");
        assert_eq!(named.add_label(block, None, "y"), Err(EditError::NameTaken));
        assert!(named.nameless().iter().all(|n| n.block != block), "{made}");
    }
    let sum = doc("+ $ 1 + 1 $ <sum>\n");
    assert_eq!(sum.targets()[0].kind, "equation");
}

#[test]
fn what_can_be_pointed_at_has_the_items_in_their_place() {
    let d = doc("= One <one>\n+ First\n+ Second <two>\n+\n\n= Three\n");
    let nameless: Vec<_> = (d.nameless().into_iter())
        .map(|n| (n.kind, n.text, n.number))
        .collect();
    assert_eq!(
        nameless,
        [
            ("item", "First".to_string(), Some("1".to_string())),
            ("heading", "Three".to_string(), None)
        ]
    );
    let two = &d.targets()[1];
    assert_eq!(
        (two.text.as_str(), two.number.as_deref()),
        ("Second", Some("2"))
    );
}

#[test]
fn the_rule_for_items_is_written_once() {
    let source = after("= One\n\n+ Two\n", |d| {
        Ok(d.ready_references("item").unwrap())
    });
    assert_eq!(source, format!("{ITEMS}\n= One\n\n+ Two\n"));
    assert_eq!(doc(&source).ready_references("item"), None);
}

#[test]
fn lists_count_under_their_headings_from_the_first_on() {
    let clauses = format!("#set enum(full: true, numbering: {CLAUSES})");
    let nth = |source: &str, words: &str| {
        let d = doc(source);
        let mut blocks = d.blocks().iter();
        blocks
            .position(|b| source[b.range.clone()].starts_with(words))
            .unwrap()
    };
    let source = "#set page(paper: \"a4\")\n\n= One\n\n+ One\n+ Two\n\n= Two\n\n+ Three\n";
    let first = nth(source, "+ Two");
    // The rule is with the settings, so that a section can move above it.
    let made = after(source, |d| Ok(d.set_clauses(first)?.0));
    let with_rule = source.replacen("\n\n", &format!("\n{clauses}\n\n"), 1);
    assert_eq!(made, with_rule);
    let (_, moved) = doc(source).set_clauses(first).unwrap();
    assert_eq!(moved as usize, made.len() - source.len());

    // The first list takes the clauses back, for all of them.
    let list = nth(&made, "+ One");
    let plain = after(&made, |d| Ok(d.set_counting(list, '1', "", ".")?.0));
    assert_eq!(plain, source);
    // Another way of counting is for that list alone, and so is any for one
    // that is not the first.
    let own = |sign: &str| format!("#set enum(full: false, numbering: \"{sign}\")");
    let lettered = after(&made, |d| Ok(d.set_counting(list, 'a', "(", ")")?.0));
    assert_eq!(
        lettered,
        with_rule
            .replace("+ One", &format!("{}\n\n+ One", own("(a)")))
            .replace("+ Two\n", &format!("+ Two\n\n{clauses}\n"))
    );
    let last = nth(&made, "+ Three");
    let made = after(&made, |d| Ok(d.set_counting(last, '1', "", ".")?.0));
    assert_eq!(
        made,
        with_rule.replace("+ Three", &format!("{}\n\n+ Three", own("1.")))
    );

    // From a later list on, the rule is before that one.
    let last = nth(source, "+ Three");
    let made = after(source, |d| Ok(d.set_clauses(last)?.0));
    assert_eq!(
        made,
        source.replace("+ Three", &format!("{clauses}\n\n+ Three"))
    );
    let list = nth(&made, "+ Three");
    let (same, _) = doc(&made).set_clauses(list).unwrap();
    assert_eq!(made[same.range], same.text);

    // Lists that have a rule of their own after it go on with that.
    let other = "+ One\n\n= Two\n\n+ Two\n\n#set enum(numbering: \"a)\")\n\n+ Three\n";
    let made = after(other, |d| Ok(d.set_clauses(0)?.0));
    assert_eq!(
        made,
        format!(
            "{clauses}\n\n{}",
            other.replace("(numbering", "(full: false, numbering")
        )
    );
    let words = "- Dot\n\nWords.\n\n#quote(block: true)[\n  + Said\n]\n\n+ One\n\n= Two\n\n";
    let other = format!(
        "{words}{}\n\n+ Three\n",
        own("a)").replace("full: false, ", "")
    );
    let made = after(&other, |d| Ok(d.set_clauses(nth(&other, "+ One"))?.0));
    assert_eq!(
        made,
        other
            .replace("+ One", &format!("{clauses}\n\n+ One"))
            .replace("(numbering: \"a)", "(full: false, numbering: \"a)")
    );
}
