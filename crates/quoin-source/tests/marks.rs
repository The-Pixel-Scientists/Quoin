//! Underlined, lowered and raised words (#198), and bold and italic beside
//! them. Highlighted, struck through and coloured ones (#281).

use std::collections::BTreeSet;

use quoin_source::{Arg, Config, Document, Dressing, Inline, Language, Mark};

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
        (Highlight, "One #highlight[two] three.\n"),
        (Strike, "One #strike[two] three.\n"),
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

/// `source` once `mark` is pressed from the start of `from` to the end of
/// `to`, with what is then selected.
fn across(source: &str, from: &str, to: &str, mark: Dressing) -> (String, String) {
    let mut doc = Document::open(source, Config::default());
    let start = source.find(from).unwrap();
    let end = start + source[start..].find(to).unwrap() + to.len();
    let (patch, selected) = doc.make_marked(start..end, mark).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let words = doc.plain_text(0..doc.source().len());
    assert_eq!(
        words,
        Document::open(source, Config::default()).plain_text(0..source.len())
    );
    (doc.source().into(), doc.source()[selected].into())
}

#[test]
fn words_that_are_partly_marked_keep_what_they_have() {
    use Dressing::*;
    for (source, from, to, mark, on, selected) in [
        (
            "#underline[one two] three four\n",
            "two",
            "three",
            Super,
            "#underline[one ]#super[#underline[two] three] four\n",
            "two] three",
        ),
        (
            "one #link(\"x\")[two three] four\n",
            "one",
            "two",
            Underline,
            "#underline[one #link(\"x\")[two]]#link(\"x\")[ three] four\n",
            "one #link(\"x\")[two",
        ),
        // The part that has it already is not marked twice.
        (
            "#underline[one two] three four\n",
            "two",
            "three",
            Underline,
            "#underline[one ]#underline[two three] four\n",
            "two three",
        ),
        (
            "#sub[one two] three\n",
            "two",
            "three",
            Super,
            "#sub[one ]#super[two three]\n",
            "two three",
        ),
        (
            "#underline[one] two three four\n",
            "one",
            "two",
            Underline,
            "#underline[one two] three four\n",
            "one two",
        ),
    ] {
        let made = across(source, from, to, mark);
        assert_eq!(made, (on.into(), selected.into()));
    }
}

#[test]
fn a_bracket_after_the_words_stays_a_bracket() {
    use Dressing::*;
    for (source, from, to, mark, on) in [
        (
            "*big #underline[item]*(s)\n",
            "big",
            "item",
            Strong,
            "big #underline[item];(s)\n",
        ),
        (
            "#link(\"x\")[y]#sub[(s)]\n",
            "(s",
            ")",
            Sub,
            "#link(\"x\")[y];(s)\n",
        ),
        (
            "a #sub[#underline[b]];(c) d\n",
            "a",
            "(c) d",
            Sub,
            "#sub[a #underline[b];(c) d]\n",
        ),
    ] {
        assert_eq!(across(source, from, to, mark).0, on);
    }
    // Typed in the middle of a mark that is turned off for it.
    for (typed, on) in [
        (";", "#underline[on];;#underline[e]\n"),
        ("(", "#underline[on];(#underline[e]\n"),
    ] {
        let mut doc = Document::open("#underline[one]\n", Config::default());
        let (patch, _) = doc.insert_unmarked(13, typed, Underline).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), on);
        assert_eq!(doc.plain_text(0..on.len()).trim(), format!("on{typed}e"));
    }
}

/// Every letter with where it is written and the marks and links it has.
fn letters(doc: &Document) -> Vec<(char, usize, BTreeSet<String>)> {
    type Letters = Vec<(char, usize, BTreeSet<String>)>;
    fn walk(inlines: &[Inline], has: &BTreeSet<String>, out: &mut Letters) {
        let with = |marks: &[Mark]| {
            let named = marks.iter().map(|m| match m {
                Mark::Strong => "strong".to_owned(),
                Mark::Emph => "emph".to_owned(),
            });
            has.iter().cloned().chain(named).collect::<BTreeSet<_>>()
        };
        for i in inlines {
            match i {
                Inline::Text {
                    text, range, marks, ..
                } => {
                    let has = with(marks);
                    for (at, c) in text.char_indices() {
                        out.push((c, range.start + at, has.clone()));
                    }
                }
                Inline::Call {
                    name, args, marks, ..
                } => {
                    let mut has = with(marks);
                    let colour = args.iter().find_map(|a| match a {
                        Arg::Call { args, .. } if name == "text" => match &args[..] {
                            [Arg::Value { source, .. }] => {
                                Some(source.trim_matches('"').to_owned())
                            }
                            _ => None,
                        },
                        Arg::Value {
                            name: Some(what),
                            source,
                            ..
                        } if name == "text" => Some(match what.as_str() {
                            "lang" => format!("lang {}", source.trim_matches('"')),
                            _ => source.clone(),
                        }),
                        _ => None,
                    });
                    match colour {
                        // The colour, size or language nearest the words is the one they have.
                        Some(colour) => {
                            has.retain(|m| kind(m) != kind(&colour) || kind(m).is_none());
                            has.insert(colour);
                        }
                        None => {
                            has.insert(name.clone());
                        }
                    }
                    for arg in args {
                        if let Arg::Content { inlines, .. } = arg {
                            walk(inlines, &has, out);
                        }
                    }
                }
                other => panic!("{other:?}"),
            }
        }
    }
    let mut out = Vec::new();
    for b in doc.view() {
        walk(&b.inlines, &BTreeSet::new(), &mut out);
    }
    out
}

#[test]
fn a_button_changes_its_own_mark_on_the_selected_letters_and_nothing_else() {
    use Dressing::*;
    let marks = [
        (Strong, "strong", ""),
        (Emph, "emph", ""),
        (Underline, "underline", ""),
        (Sub, "sub", "super"),
        (Super, "super", "sub"),
        (Highlight, "highlight", ""),
        (Strike, "strike", ""),
    ];
    for source in [
        "ab (c)",
        "a *b c*(d)",
        "*a _b c_ d* e",
        "a #underline[b c] d",
        "a #sub[b #super[c] d];(e)",
        "#link(\"x\")[a *b* c];(d) e",
        "*a #underline[b]*(c) d",
        "#underline[a #link(\"x\")[b _c_]] d#sub[e];[f]",
        "#strong[a]b *c*",
        "_a *b*_ #emph[c]d",
        "#underline[a *b*]#underline[(c)];(d)",
    ] {
        let doc = Document::open(source, Config::default());
        let was = letters(&doc);
        for (first, last) in (0..was.len()).flat_map(|a| (a..was.len()).map(move |b| (a, b))) {
            // One of two brackets cannot be marked without the other.
            let brackets = |c| was[first..=last].iter().filter(|l| l.0 == c).count();
            if brackets('[') != brackets(']') {
                continue;
            }
            let range = was[first].1..was[last].1 + was[last].0.len_utf8();
            for (mark, name, other) in marks {
                let what = format!("{source:?} {:?} {name}", &source[range.clone()]);
                let Ok((patch, selected)) = doc.make_marked(range.clone(), mark) else {
                    panic!("{what} was refused");
                };
                let mut doc = Document::open(source, Config::default());
                doc.apply(&patch).expect(&what);
                let now = letters(&doc);
                let what = format!("{what} became {:?}", doc.source());
                assert_eq!(now.len(), was.len(), "{what}");
                let on = !was[first..=last].iter().all(|l| l.2.contains(name));
                for (i, (old, new)) in was.iter().zip(&now).enumerate() {
                    let mut has = old.2.clone();
                    if (first..=last).contains(&i) {
                        has.remove(name);
                        if on {
                            has.insert(name.to_owned());
                            has.remove(other);
                        }
                    }
                    assert_eq!((new.0, &new.2), (old.0, &has), "{what}, letter {i}");
                }
                let end = now[last].1 + now[last].0.len_utf8();
                assert_eq!(selected, now[first].1..end, "{what}");
            }
        }
    }
}

#[test]
fn words_are_set_in_a_colour_and_back() {
    let red = Dressing::Colour(Some([0xb0, 0, 0x20]));
    let set = |source: &str, words: &str, mark| {
        let mut doc = Document::open(source, Config::default());
        let at = source.find(words).unwrap();
        let (patch, selected) = doc.make_marked(at..at + words.len(), mark).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(&doc.source()[selected], words, "{}", doc.source());
        doc.source().to_string()
    };
    let on = "One #text(fill: rgb(\"#b00020\"))[two] three.\n";
    assert_eq!(set("One two three.\n", "two", red), on);
    assert_eq!(set(on, "two", red), on);
    assert_eq!(set(on, "two", Dressing::Colour(None)), "One two three.\n");
    // A colour written by its name is one too.
    let named = "One #text(fill: blue)[two].\n";
    assert_eq!(set(named, "two", Dressing::Colour(None)), "One two.\n");
    // Words that have more said of them keep it.
    let sized = "One #text(fill: blue, size: 9pt)[two].\n";
    assert_eq!(set(sized, "two", Dressing::Colour(None)), sized);
    // All of the words gone takes the colour with them.
    let doc = Document::open(on, Config::default());
    let at = on.find("two").unwrap();
    let gone = doc.delete_range(at..at + 3).unwrap();
    assert_eq!(&on[gone.range], "#text(fill: rgb(\"#b00020\"))[two]");
}

#[test]
fn a_colour_or_a_size_goes_on_the_selected_letters_and_nothing_else() {
    let new = [0x12, 0x34, 0x56];
    let marks = [
        (Dressing::Colour(Some(new)), Some("#123456")),
        (Dressing::Colour(None), None),
        (Dressing::Size(Some(125)), Some("1.25em")),
        (Dressing::Size(None), None),
        (Dressing::Language(Language::new("cy")), Some("lang cy")),
        (Dressing::Language(None), None),
    ];
    for source in [
        "ab (c)",
        "a #text(fill: rgb(\"#aa0000\"))[b c d] e",
        "a #text(fill: rgb(\"#aa0000\"))[b #text(fill: rgb(\"#00aa00\"))[c] d];(e)",
        "*a #text(fill: rgb(\"#aa0000\"))[b]*(c) d",
        "#underline[a #text(fill: rgb(\"#aa0000\"))[b _c_]] d#sub[e];[f]",
        "#text(fill: rgb(\"#aa0000\"))[a *b*]#text(fill: rgb(\"#00aa00\"))[(c)];(d)",
        "#highlight[a #strike[b]] c",
        "a #text(size: 2em)[b #text(fill: rgb(\"#aa0000\"))[c] d];(e)",
        "*a #text(size: 0.8em)[b]*(c) #text(fill: rgb(\"#aa0000\"))[d #text(size: 3em)[e]]",
        "a #text(lang: \"fr\")[b #text(size: 2em)[c] _d_];(e)",
    ] {
        let doc = Document::open(source, Config::default());
        let was = letters(&doc);
        for (first, last) in (0..was.len()).flat_map(|a| (a..was.len()).map(move |b| (a, b))) {
            let brackets = |c| was[first..=last].iter().filter(|l| l.0 == c).count();
            if brackets('[') != brackets(']') {
                continue;
            }
            let range = was[first].1..was[last].1 + was[last].0.len_utf8();
            for (mark, gives) in marks {
                let what = format!("{source:?} {:?} {mark:?}", &source[range.clone()]);
                let (patch, selected) = doc
                    .make_marked(range.clone(), mark)
                    .unwrap_or_else(|_| panic!("{what} was refused"));
                let mut doc = Document::open(source, Config::default());
                doc.apply(&patch).expect(&what);
                let now = letters(&doc);
                let what = format!("{what} became {:?}", doc.source());
                assert_eq!(now.len(), was.len(), "{what}");
                for (i, (old, new)) in was.iter().zip(&now).enumerate() {
                    let mut has = old.2.clone();
                    if (first..=last).contains(&i) {
                        let what = match mark {
                            Dressing::Colour(_) => "fill",
                            Dressing::Size(_) => "size",
                            _ => "lang",
                        };
                        has.retain(|m| kind(m) != Some(what));
                        has.extend(gives.map(str::to_owned));
                    }
                    assert_eq!((new.0, &new.2), (old.0, &has), "{what}, letter {i}");
                }
                let end = now[last].1 + now[last].0.len_utf8();
                assert_eq!(selected, now[first].1..end, "{what}");
            }
        }
    }
}

/// Which of the things that words can be given `mark` is.
fn kind(mark: &str) -> Option<&'static str> {
    let is = [
        ("fill", mark.starts_with('#')),
        ("size", mark.ends_with("em")),
        ("lang", mark.starts_with("lang ")),
    ];
    is.into_iter().find(|(_, is)| *is).map(|(name, _)| name)
}

#[test]
fn words_are_said_to_be_of_another_language() {
    let welsh = Dressing::Language(Language::new("cy"));
    assert_eq!(
        pressed("The «hiraeth» of it.\n", welsh),
        "The #text(lang: \"cy\")[«hiraeth»] of it.\n"
    );
    assert_eq!(
        pressed(
            "A #text(lang: \"fr\")[«plat»] here.\n",
            Dressing::Language(None)
        ),
        "A «plat» here.\n"
    );
    for (code, known) in [("cy", true), ("cym", true), ("en-gb", false), ("Cy", false)] {
        assert_eq!(Language::new(code).is_some(), known, "{code}");
    }
}

#[test]
fn words_are_made_larger_and_as_they_were() {
    let large = Dressing::Size(Some(150));
    assert_eq!(
        pressed("One «two» three.\n", large),
        "One #text(size: 1.5em)[«two»] three.\n"
    );
    // One size in place of another, and never one in another.
    assert_eq!(
        pressed(
            "#text(size: 1.5em)[One «two» three.]\n",
            Dressing::Size(Some(80))
        ),
        "#text(size: 1.5em)[One ]#text(size: 0.8em)[«two»]#text(size: 1.5em)[ three.]\n"
    );
    assert_eq!(
        pressed("One #text(size: 14pt)[«two»].\n", Dressing::Size(None)),
        "One «two».\n"
    );
    // A colour stays, in a call of its own.
    assert_eq!(
        pressed("#text(fill: red)[«One»]\n", large),
        "#text(fill: red)[#text(size: 1.5em)[«One»]]\n"
    );
}

/// `source`, with « and » around what is selected, once `mark` is pressed,
/// with the same around what is selected then.
fn pressed(source: &str, mark: Dressing) -> String {
    let from = source.find('«').unwrap();
    let to = source.find('»').unwrap() - '«'.len_utf8();
    let mut doc = Document::open(source.replace(['«', '»'], ""), Config::default());
    let (patch, now) = doc.make_marked(from..to, mark).unwrap();
    doc.apply(&patch).unwrap();
    let mut made = doc.source().to_string();
    made.insert(now.end, '»');
    made.insert(now.start, '«');
    made
}

#[test]
fn a_mark_goes_on_each_paragraph_of_a_selection() {
    for (mark, plain, marked) in [
        (
            Dressing::Strong,
            "«One.\n\n= Two\n\n- three\n- four» x\n",
            "*«One.*\n\n= *Two*\n\n- *three*\n- *four»* x\n",
        ),
        (
            Dressing::Emph,
            "a «b\n\n#quote(block: true)[c]\n\n#table(columns: 2, [d], [e f»])\n",
            "a _«b_\n\n#quote(block: true)[_c_]\n\n#table(columns: 2, [_d_], [_e f»_])\n",
        ),
        (
            Dressing::Highlight,
            "#align(center)[a «b\n\n- c» d]\n",
            "#align(center)[a #highlight[«b]\n\n- #highlight[c»] d]\n",
        ),
        // Settings, maths of its own and locked Typst stay as they are.
        (
            Dressing::Strong,
            "«a $x$\n\n$ y $\n\n#set text(red)\n\n#unknown[t]\n\nb»\n",
            "*«a $x$*\n\n$ y $\n\n#set text(red)\n\n#unknown[t]\n\n*b»*\n",
        ),
    ] {
        assert_eq!(pressed(plain, mark), marked);
        assert_eq!(pressed(marked, mark), plain);
    }
    // Nothing of the first paragraph is selected but its end.
    let made = pressed("a«\n\nb»\n", Dressing::Strong);
    assert_eq!(made, "a\n\n*«b»*\n");
    // What has it already keeps it, until all of it does.
    let made = pressed("*«a*\n\nb»\n", Dressing::Strong);
    assert_eq!(made, "*«a*\n\n*b»*\n");
}

/// Every mark comes off at once, and links and paragraphs stay as they are.
#[test]
fn words_are_made_plain() {
    let plain = |source: &str, from: &str, to: &str| {
        let mut doc = Document::open(source, Config::default());
        let start = source.find(from).unwrap();
        let end = source.rfind(to).unwrap() + to.len();
        let (patch, now) = doc.make_plain(start..end).unwrap()?;
        doc.apply(&patch).unwrap();
        assert_eq!(doc.error_count(), 0, "{}", doc.source());
        let words = &doc.source()[now];
        assert!(words.starts_with(from) && words.contains(to), "{words}");
        Some(doc.source().to_string())
    };
    let source = "One *two _three_* #underline[four #highlight[five]] #strike[six] H#sub[2]O and #text(fill: rgb(\"#aa0000\"))[red].\n";
    assert_eq!(
        plain(source, "One", "red").as_deref(),
        Some("One two three four five six H2O and red.\n")
    );
    // Only what is selected, and the rest keeps it.
    assert_eq!(
        plain("*One two three*\n", "two", "two").as_deref(),
        Some("#strong[One ]two#strong[ three]\n")
    );
    // Over paragraphs, an item and a heading, and with a link among them.
    assert_eq!(
        plain(
            "= The _long_ way\n\nA *bold* #link(\"https://example.org\")[place].\n\n- #underline[An item]\n",
            "The",
            "item"
        )
        .as_deref(),
        Some("= The long way\n\nA bold #link(\"https://example.org\")[place].\n\n- An item\n")
    );
    assert_eq!(plain("Nothing on it.\n", "Nothing", "it"), None);
}

#[test]
fn a_selection_from_the_edge_of_dressed_words_takes_none_of_them() {
    let source = "An _it_ and *bold* end.\n";
    let doc = Document::open(source, Config::default());
    // From just inside the end of the first to just inside the second.
    let from = source.find("_ and").unwrap();
    let to = source.find("bold").unwrap();
    let (patch, _) = doc.make_marked(from..to, Dressing::Underline).unwrap();
    let mut doc = Document::open(source, Config::default());
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "An _it_#underline[ and ]*bold* end.\n");
}

#[test]
fn words_are_made_to_look_like_others() {
    use Dressing::*;
    let config = || {
        let mut config = Config::default();
        let styles = "[tool.quoin]\ncharacter-styles = [\"term\", \"warm\"]\n";
        config.add_declarations(styles).unwrap();
        config
    };
    let alike = |source: &str, from: &str, to: &str, marks: &[Dressing], style: Option<&str>| {
        let mut doc = Document::open(source, config());
        let at = source.find(from).unwrap()..source.rfind(to).unwrap() + to.len();
        let made = doc.make_alike(at, marks, style).expect(source);
        made.map(|(patch, now)| {
            doc.apply(&patch).unwrap();
            assert!(doc.source()[now.clone()].contains(from), "{now:?}");
            doc.source().to_string()
        })
    };
    let red = Colour(Some([176, 0, 32]));
    // What they had goes, and the rest of it stays.
    assert_eq!(
        alike("_One two_ three.\n", "two", "two", &[Strong], None).as_deref(),
        Some("#emph[One ]*two* three.\n")
    );
    assert_eq!(
        alike("One two.\n\n- Three.\n", "One", "Three", &[Emph, red], None).as_deref(),
        Some(
            "#text(fill: rgb(\"#b00020\"))[_One two._]\n\n- #text(fill: rgb(\"#b00020\"))[_Three_].\n"
        )
    );
    // Out of one style and into another, or out of it for good.
    assert_eq!(
        alike(
            "A #term[fender] here.\n",
            "fender",
            "fender",
            &[Strong],
            Some("warm")
        )
        .as_deref(),
        Some("A #warm[*fender*] here.\n")
    );
    assert_eq!(
        alike("A #term[fender] here.\n", "fender", "fender", &[], None).as_deref(),
        Some("A fender here.\n")
    );
    assert_eq!(
        alike("A *fender*.\n", "fender", "fender", &[Strong], None),
        None
    );
}
