//! The header, footer and page numbers of a document (#197).

use quoin_source::{Config, Document, Running, Side};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

/// The source once `change` is made to what it has, and read back the same.
fn set(source: &str, change: impl Fn(&mut Running)) -> String {
    let mut doc = open(source);
    let mut want = doc.running();
    change(&mut want);
    let patch = doc.set_running(&want).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    if want.numbers.is_none() {
        (want.top, want.side) = (false, Side::Center);
    }
    assert_eq!(doc.running(), want, "{}", doc.source());
    doc.source().to_string()
}

fn number(r: &mut Running, pattern: &str, top: bool, side: Side) {
    r.numbers = Some(format!("\"{pattern}\""));
    (r.top, r.side) = (top, side);
}

#[test]
fn a_number_goes_where_it_is_asked_and_comes_off_again() {
    let bare = "#set page(paper: \"a4\")\n\nHello.\n";
    let bottom = set(bare, |r| number(r, "1", false, Side::Center));
    assert_eq!(
        bottom,
        "#set page(paper: \"a4\", numbering: \"1\")\n\nHello.\n"
    );
    let top = set(&bottom, |r| number(r, "1 of 1", true, Side::Right));
    assert!(
        top.contains("numbering: \"1 of 1\", number-align: top + right)"),
        "{top}"
    );
    assert_eq!(set(&top, |r| r.numbers = None), bare);
    // With no rule for the page there is a new one.
    assert_eq!(
        set("Hello.\n", |r| number(r, "i", false, Side::Left)),
        "#set page(numbering: \"i\", number-align: left)\n\nHello.\n"
    );
}

#[test]
fn words_carry_the_number_that_shares_their_edge() {
    let source = "#set page(numbering: \"1\")\n\nHello.\n";
    let header = set(source, |r| r.header = "Draft #2 - *not* final".into());
    assert!(
        header.contains(r"header: [Draft \#2 \- \*not\* final])"),
        "{header}"
    );
    for side in [Side::Left, Side::Center, Side::Right] {
        for pattern in ["1", "1 of 1"] {
            let both = set(source, |r| {
                number(r, pattern, false, side);
                r.footer = "1. Annual report".into();
            });
            assert!(both.contains("counter(page).display("), "{both}");
            assert_eq!(both.contains("both: true"), pattern != "1");
            // The number leaves for the top, and the words stay.
            let apart = set(&both, |r| r.top = true);
            assert!(!apart.contains("counter(page)"), "{apart}");
            // The words go, and Typst draws the number.
            let alone = set(&both, |r| r.footer.clear());
            assert!(!alone.contains("footer"), "{alone}");
        }
    }
    // Words alone, in a document that asks for a number Typst then leaves out.
    let hidden = open("#set page(numbering: \"1\", footer: [Draft])\n\nHello.\n");
    assert_eq!(hidden.running().numbers, None);
    assert_eq!(hidden.running().footer, "Draft");
    assert_eq!(
        set(hidden.source(), |r| r.footer.clear()),
        "#set page()\n\nHello.\n"
    );
}

#[test]
fn words_may_be_right_before_the_number() {
    let source = "#set page(numbering: \"1\")\n\nHello.\n";
    let vale = set(source, |r| {
        number(r, "1", true, Side::Right);
        r.header = "Vale".into();
        r.beside = true;
    });
    assert!(
        vale.contains("header: align(right, [Vale #context counter(page).display()]))"),
        "{vale}"
    );
    for side in [Side::Left, Side::Center, Side::Right] {
        for bare_first in [false, true] {
            let page = set(source, |r| {
                number(r, "1 of 1", false, side);
                r.footer = "Page".into();
                (r.beside, r.bare_first) = (true, bare_first);
            });
            // Apart again, as they are without it.
            let apart = set(&page, |r| r.beside = false);
            let never = set(source, |r| {
                number(r, "1 of 1", false, side);
                (r.footer, r.bare_first) = ("Page".into(), bare_first);
            });
            assert_eq!(apart, never);
        }
    }
}

#[test]
fn a_footer_written_by_hand_is_left_alone() {
    let source = "#set page(footer: context [_Mine_ #counter(page).display()])\n\nHello.\n";
    let doc = open(source);
    let now = doc.running();
    assert!(now.footer_by_hand && !now.header_by_hand);
    let mut want = now.clone();
    number(&mut want, "1", false, Side::Center);
    assert!(doc.set_running(&want).is_err());
    let after = set(source, |r| {
        number(r, "1", true, Side::Right);
        r.header = "Draft".into();
    });
    assert!(
        after.contains("footer: context [_Mine_ #counter(page).display()]"),
        "{after}"
    );
    let dashes = open("#set page(header: [Draft -- 5~May])").running();
    assert_eq!(dashes.header, "Draft \u{2013} 5\u{a0}May");
    assert!(open("#set page(header: none)").running().header_by_hand);
    assert!(
        open("#set page(header: [A *bold* one])")
            .running()
            .header_by_hand
    );
}

#[test]
fn a_rule_for_one_part_is_not_the_whole_documents() {
    let source = "#set text(size: 11pt)\n\nHello.\n\n#set page(flipped: true)\n\nWide.\n";
    assert_eq!(
        set(source, |r| number(r, "1", false, Side::Center)),
        "#set text(size: 11pt)\n#set page(numbering: \"1\")\n\nHello.\n\n#set page(flipped: true)\n\nWide.\n"
    );
    // One that turns them off for an appendix still does.
    let source = "#set page(paper: \"a4\")\n\nHello.\n\n#set page(numbering: none)\n\nMore.\n";
    assert_eq!(
        set(source, |r| number(r, "1", false, Side::Center)),
        "#set page(paper: \"a4\", numbering: \"1\")\n\nHello.\n\n#set page(numbering: none)\n\nMore.\n"
    );
    assert!(open(source).running().later);
    let source = "Hello.\n\n#set page(foreground: none)\n\nMore.\n";
    assert!(open(source).running().later);
    assert!(
        !open("#set page(numbering: \"1\")\n\nHello.\n")
            .running()
            .later
    );
}

#[test]
fn only_what_changes_is_written() {
    // Not into the comment after the last argument.
    let source = "#set page(\n  paper: \"a4\", // for print\n)\n\nHello.\n";
    assert_eq!(
        set(source, |r| r.header = "Draft".into()),
        "#set page(\n  paper: \"a4\", header: [Draft] // for print\n)\n\nHello.\n"
    );
    // A header stays as it is written when a number goes at the bottom.
    let source = "#set page(header: [Draft -- 5~May])\n\nHello.\n";
    assert_eq!(
        set(source, |r| number(r, "1", false, Side::Center)),
        "#set page(header: [Draft -- 5~May], numbering: \"1\")\n\nHello.\n"
    );
    // The words were all that printed the number, and it stays without them.
    let source = "#set page(footer: [Draft #h(1fr) #context counter(page).display()])\n\nHello.\n";
    assert_eq!(
        set(source, |r| r.footer.clear()),
        "#set page(numbering: \"1\", number-align: right)\n\nHello.\n"
    );
}

#[test]
fn a_document_says_what_lays_it_out() {
    let look = |s: &str| open(s).running().look;
    assert_eq!(look("#show: report\n\nHi\n").as_deref(), Some("report"));
    assert_eq!(
        look("#show: house.report.with(title: [A])\n").as_deref(),
        Some("house")
    );
    assert_eq!(
        look("#show heading: set text(red)\n#show \"a\": [b]\n"),
        None
    );
}

#[test]
fn nothing_changed_is_nothing_written() {
    let doc = open("#set page(numbering: \"1\", number-align: end)\n\nHello.\n");
    let patch = doc.set_running(&doc.running()).unwrap();
    assert!(patch.range.is_empty() && patch.text.is_empty());
}

#[test]
fn words_across_the_pages_come_and_go() {
    let plain = "#set page(paper: \"a4\")\n\nWords.\n";
    let marked = set(plain, |r| r.mark = "DRAFT".into());
    assert_eq!(
        marked,
        "#set page(paper: \"a4\", foreground: layout(page => rotate(-45deg, text(size: calc.min(page.width, page.height) * 27%, weight: \"bold\", fill: luma(50%, 20%), \"DRAFT\"))))\n\nWords.\n"
    );
    // With what else runs along them, and words of any length and sign.
    let both = set(&marked, |r| {
        r.mark = "Not for \"others\" (yet)".into();
        r.header = "Tides".into();
    });
    assert!(both.contains("header: [Tides"), "{both}");
    let again = set(&both, |r| {
        r.mark = String::new();
        r.header = String::new();
    });
    assert_eq!(again, plain);
}

#[test]
fn what_else_is_over_the_pages_stays() {
    for over in [
        "image(\"a.png\")",
        "[DRAFT]",
        "layout(page => rotate(-45deg, text(size: calc.min(page.width, page.height) * 5%, weight: \"bold\", fill: luma(50%, 20%), \"DRAFT\")))",
    ] {
        let source = format!("#set page(foreground: {over})\n\nWords.\n");
        let doc = open(&source);
        let mut want = doc.running();
        assert!(want.mark_by_hand && want.mark.is_empty(), "{over}");
        want.mark = "SAMPLE".into();
        assert_eq!(doc.set_running(&want).unwrap().text, "");
    }
    assert!(!open("#set page(foreground: none)\n").running().mark_by_hand);
}

#[test]
fn the_first_page_can_go_without() {
    let plain = "#set page(paper: \"a4\", numbering: \"1\")\n\nWords.\n";
    let bare = set(plain, |r| r.bare_first = true);
    assert_eq!(
        bare,
        "#set page(paper: \"a4\", numbering: \"1\", footer: context if here().page() > 1 { align(center, context counter(page).display()) })\n\nWords.\n"
    );
    // The words and the number of each edge, moved and changed.
    let both = set(&bare, |r| {
        r.header = "Tides".into();
        number(r, "1 of 1", false, Side::Right);
    });
    for part in [
        "header: context if here().page() > 1 { [Tides] }",
        "footer: context if here().page() > 1 { align(right, context counter(page).display(both: true)) }",
    ] {
        assert!(both.contains(part), "{both}");
    }
    let top = set(&both, |r| number(r, "1", true, Side::Center));
    assert!(!top.contains("footer"), "{top}");
    // Every page again.
    let again = set(&top, |r| {
        r.bare_first = false;
        r.header = String::new();
        number(r, "1", false, Side::Center);
    });
    assert_eq!(again, plain);
}

/// A line round the page (#428).
#[test]
fn a_line_round_the_page_comes_and_goes() {
    use quoin_source::Frame;

    let plain = "#set page(paper: \"a4\")\n\nWords.\n";
    let mut now = plain.to_string();
    for frame in Frame::ALL {
        now = set(&now, |r| r.frame = Some(frame));
        assert_eq!(open(&now).running().frame, Some(frame), "{now}");
    }
    let blue = set(&now, |r| r.frame_colour = Some("#1f3a5f".into()));
    let read = open(&blue).running();
    assert_eq!(read.frame, Some(Frame::Double));
    assert_eq!(read.frame_colour.as_deref(), Some("#1f3a5f"));
    assert!(blue.contains("stroke: 0.75pt + rgb(\"#1f3a5f\")"), "{blue}");
    assert_eq!(set(&blue, |r| r.frame_colour = None), now);
    // Only a colour is written.
    let mut want = open(&now).running();
    want.frame_colour = Some("#\" + x".into());
    assert_eq!(open(&now).set_running(&want).unwrap().text, "");
    let marked = set(&now, |r| r.mark = "DRAFT".into());
    assert_eq!(open(&marked).running().frame, Some(Frame::Double));
    let without = set(&marked, |r| {
        r.mark = String::new();
        r.frame = None;
    });
    assert_eq!(without, plain);
    // What else is behind the words stays.
    let own = open("#set page(background: image(\"a.png\", width: 3cm))\n\nWords.\n");
    let mut want = own.running();
    assert!(want.frame_by_hand && want.frame.is_none());
    want.frame = Some(Frame::Thin);
    assert_eq!(own.set_running(&want).unwrap().text, "");
}

/// Issue #471.
#[test]
fn a_picture_goes_behind_the_words_with_the_line_or_without() {
    use quoin_source::{Behind, Frame};

    let plain = "#set page(paper: \"a4\")\n\nWords.\n";
    let picture = |first: bool| Behind {
        path: "assets/our \"best\" paper.png".into(),
        first,
    };
    for first in [false, true] {
        for frame in [None, Some(Frame::Double)] {
            let now = set(plain, |r| {
                (r.behind, r.frame) = (Some(picture(first)), frame);
            });
            assert_eq!(open(&now).error_count(), 0, "{now}");
            let read = open(&now).running();
            assert_eq!((read.behind, read.frame), (Some(picture(first)), frame));
            assert!(!read.frame_by_hand);
            // Each comes off without the other.
            let line = set(&now, |r| r.behind = None);
            assert_eq!(open(&line).running().frame, frame);
            if frame.is_some() {
                let red = set(&now, |r| r.frame_colour = Some("#a32020".into()));
                let read = open(&red).running();
                assert_eq!(read.frame_colour.as_deref(), Some("#a32020"));
                assert_eq!((read.behind, read.frame), (Some(picture(first)), frame));
            }
            let alone = set(&now, |r| r.frame = None);
            assert_eq!(open(&alone).running().behind, Some(picture(first)));
            assert_eq!(set(&alone, |r| r.behind = None), plain);
        }
    }
}

/// Issue #445.
#[test]
fn the_header_can_have_the_heading_that_a_page_is_under() {
    let source = "#set page(numbering: \"1\")\n\n= One\n";
    for words in ["", "The night *ferry*"] {
        for (top, side) in [
            (false, Side::Center),
            (true, Side::Left),
            (true, Side::Center),
            (true, Side::Right),
        ] {
            for bare_first in [false, true] {
                let with = set(source, |r| {
                    r.chapter = true;
                    r.header = words.into();
                    r.bare_first = bare_first;
                    number(r, "1", top, side);
                });
                assert!(with.contains("query(heading.where(level: 1))"));
                assert!(!with.contains("#h(1fr) #h(1fr)"), "{with}");
                let without = set(&with, |r| {
                    r.chapter = false;
                    r.header = String::new();
                    r.bare_first = false;
                    number(r, "1", false, Side::Center);
                });
                assert_eq!(without, source);
            }
        }
    }
    // It is for the header only.
    let by_hand = set(source, |r| r.chapter = true).replace("header:", "footer:");
    assert!(open(&by_hand).running().footer_by_hand);
}
