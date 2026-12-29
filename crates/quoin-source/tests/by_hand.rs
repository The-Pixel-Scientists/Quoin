//! Real headings, lists, captions and a title of those made by hand (#528).

use quoin_source::{Config, Document, Meant};

fn found(source: &str) -> Vec<(Meant, String, usize)> {
    let doc = Document::open(source, Config::default());
    let all = doc.by_hand().into_iter();
    all.map(|f| (f.what, f.words, f.count)).collect()
}

/// The document with all of it made real, but for the places in `left`.
fn tidied(source: &str, left: &[usize]) -> String {
    let mut doc = Document::open(source, Config::default());
    let chosen: Vec<usize> = (0..doc.by_hand().len())
        .filter(|i| !left.contains(i))
        .collect();
    let patch = doc.make_real(&chosen).unwrap();
    let undo = doc.apply_locked(&patch).unwrap();
    let made = doc.source().to_string();
    doc.apply_locked(&undo).unwrap();
    assert_eq!(doc.source(), source);
    made
}

const PACK: &str = r#"#set text(lang: "en")

#align(center)[#text(size: 1.8em)[*HARBOUR USERS*]]

#align(center)[#text(size: 1.25em)[Meeting pack – 14 January]]

Date:\u{9}Thursday

#text(size: 1.25em)[*1\. Apologies*]

From A. Smith .

#text(size: 1.25em)[*2\. Minutes*]

• Buoy 4 is mended

• The light is *out*

#text(size: 1.25em)[*3\. Budget*]

#table(
  columns: 2,
  [a], [b],
)

#text(size: 0.8em)[_Table 1: Budget to date_]

*#underline[Next meeting]*

a) Jo to call

b) Sam to paint

c) All to check

*Signed*
"#;

#[test]
fn a_pack_made_by_hand_gets_its_headings_lists_and_title() {
    use Meant::*;
    let one = |what, words: &str| (what, words.to_string(), 1);
    assert_eq!(
        found(PACK),
        [
            one(Title, "HARBOUR USERS"),
            (HeadingNumbers, String::new(), 3),
            one(Heading(1), "1. Apologies"),
            one(Heading(1), "2. Minutes"),
            (Bullets, "Buoy 4 is mended".into(), 2),
            one(Heading(1), "3. Budget"),
            one(Caption, "Budget to date"),
            one(Heading(2), "Next meeting"),
            (Numbers, "Jo to call".into(), 3),
        ]
    );
    let made = tidied(PACK, &[]);
    assert_eq!(
        made,
        r#"#set text(lang: "en")
#set heading(numbering: "1.1")
#show title: set align(center)
#show <unnumbered>: set heading(numbering: none)

#title[HARBOUR USERS]

#align(center)[#text(size: 1.25em)[Meeting pack – 14 January]]

Date:\u{9}Thursday

= Apologies

From A. Smith .

= Minutes

- Buoy 4 is mended
- The light is *out*

= Budget

#figure(
  table(
    columns: 2,
    [a], [b],
  ),
  caption: [Budget to date],
)

== Next meeting <unnumbered>

#set enum(numbering: "a)")

+ Jo to call
+ Sam to paint
+ All to check

#set enum(numbering: "1.")

*Signed*
"#
    );
    // Nothing is left to do.
    assert_eq!(found(&made), []);
}

#[test]
fn what_is_not_ticked_stays_as_it_is() {
    // Without the title, the numbers, a heading and the first list.
    let made = tidied(PACK, &[0, 1, 3, 4]);
    for part in [
        "#align(center)[#text(size: 1.8em)[*HARBOUR USERS*]]",
        "= 1\\. Apologies\n",
        "#text(size: 1.25em)[*2\\. Minutes*]",
        "• Buoy 4 is mended\n\n• The light",
        "== Next meeting\n",
    ] {
        assert!(made.contains(part), "{part}\n{made}");
    }
    assert!(!made.contains("#set heading"));
    let doc = Document::open(PACK, Config::default());
    assert!(doc.make_real(&[99]).is_err());
    assert_eq!(doc.make_real(&[]).unwrap().text, "");
}

#[test]
fn ordinary_words_are_left_alone() {
    for source in [
        "",
        "= Title\n\n*Note:* this is bold at its start only.\n\nAnd more.\n",
        // An address, and the name at the end of a letter.
        "*Harbour Trust*\n\n*12 Quay Street*\n\n*Whitby*\n\nDear Jo\n\n*Ada Smith*\n",
        // A whole sentence in bold.
        "Read this.\n\n*Nobody may use the slipway after dark.*\n\nMore.\n",
        "One.\n\n– said once only\n\nTwo.\n\n1\\. alone\n\nThree.\n\n1990\\. A year.\n\n1991\\. The next.\n",
        "Table 1 shows the boats.\n\n#table(columns: 1, [a])\n\nTable of contents\n",
        "Table 1: Not beside one\n\nWords.\n\n#table(columns: 1, [a])\n",
        "2) two\n\n3) three\n\na) one\n\nc) three\n",
        "- real\n- items\n\n+ one\n+ two\n",
        "*#text(size: 0.7em)[Small print]*\n\nWords.\n",
        "*Sum $x$*\n\nWords.\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn bold_lines_go_under_the_headings_that_are_there() {
    let source =
        "= Report\n\n*Why we did it*\n\nWords.\n\n== Part\n\nMore.\n\n*How we did it*\n\nWords.\n";
    let levels: Vec<Meant> = found(source).into_iter().map(|f| f.0).collect();
    assert_eq!(levels, [Meant::Heading(3), Meant::Heading(3)]);
    let made = tidied(source, &[]);
    assert!(made.contains("=== Why we did it\n\nWords."), "{made}");
}

#[test]
fn numbers_with_dots_say_how_deep_a_heading_is() {
    let source = "*1 Boats*\n\nA.\n\n*1.1 Large*\n\nB.\n\n*1.2 Small*\n\nC.\n\n*2 Nets*\n\nD.\n";
    // One with neither a dot nor a bracket could be the start of the words.
    assert!(found(source).iter().all(|f| f.0 != Meant::HeadingNumbers));
    let source = source.replace("*1 ", "*1. ").replace("*2 ", "*2. ");
    let made = tidied(&source, &[]);
    assert_eq!(
        made,
        "#set heading(numbering: \"1.1\")\n\n= Boats\n\nA.\n\n== Large\n\nB.\n\n== Small\n\nC.\n\n= Nets\n\nD.\n"
    );
    // Numbers that skip one are kept as they are typed.
    let skips = found(&source.replace("1.2", "1.3"));
    assert!(skips.iter().all(|f| f.0 != Meant::HeadingNumbers));
}

#[test]
fn lists_with_dashes_and_numbers_and_captions_over_tables() {
    let source = "Bring:\n\n\\- rope\n\n\\- a lamp\n\n1\\. Knock\n\n2\\. Wait\n\n(i) one\n\n(ii) two\n\n(iii) three\n\n*Table 2 – Crew*\n\n#table(columns: 1, [a])\n";
    let made = tidied(source, &[]);
    assert_eq!(
        made,
        "Bring:\n\n- rope\n- a lamp\n\n+ Knock\n+ Wait\n\n#set enum(numbering: \"(i)\")\n\n+ one\n+ two\n+ three\n\n#set enum(numbering: \"1.\")\n\n#figure(\n  table(columns: 1, [a]),\n  caption: [Crew],\n)\n"
    );
}

#[test]
fn numbers_say_how_deep_others_that_look_the_same_are() {
    let source = "*#text(size: 1.4em)[1\\. BOATS]*\n\nA.\n\n*1.1\\u{9}Large*\n\nB.\n\no\\u{9}rope\n\no\\u{9}lamp\n\n*#text(size: 1.4em)[2\\. NETS]*\n\nC.\n\n*#underline[What to do]*\n\nD.\n\n*Notes*\n\nE.\n\nYours\n\n*Ada Smith*\n\n*Harbour Master*\n";
    let whats: Vec<_> = found(source).into_iter().map(|f| (f.0, f.2)).collect();
    assert_eq!(
        whats,
        [
            (Meant::HeadingNumbers, 3),
            (Meant::Heading(1), 1),
            (Meant::Heading(2), 1),
            (Meant::Bullets, 2),
            (Meant::Heading(1), 1),
            (Meant::Heading(2), 1),
            (Meant::Heading(2), 1),
        ]
    );
    let made = tidied(source, &[]);
    for part in [
        "\n= BOATS\n",
        "\n== Large\n",
        "\n- rope\n- lamp\n",
        "\n== Notes <unnumbered>\n",
        "\n*Ada Smith*\n",
    ] {
        assert!(made.contains(part), "{part}\n{made}");
    }
}

#[test]
fn a_typed_table_of_contents_is_kept_up_from_then_on() {
    let source = "*CONTENTS*\n\n1\\. Welcome\\.\\.\\.\\.\\.\\.2\n\n2\\. Your rent\\.\\.\\.\\. 3\n\n3\\. Repairs\\u{9}\\u{9}4\n\n4\\. Leaving … 5\n\n#pagebreak()\n\n*1\\. Welcome*\n\nA.\n\n*2\\. Your rent*\n\nB.\n\n*3\\. Repairs:*\n\nC.\n\n*4\\. Leaving*\n\nD.\n\n\\- in writing\n\n\\-by post\n\n\\- by hand\n";
    let made = tidied(source, &[]);
    assert_eq!(
        made,
        "#set heading(numbering: \"1.1\")\n\n#outline()\n\n#pagebreak()\n\n= Welcome\n\nA.\n\n= Your rent\n\nB.\n\n= Repairs:\n\nC.\n\n= Leaving\n\nD.\n\n- in writing\n- by post\n- by hand\n"
    );
    // A menu names nothing further down.
    let menu = "*Menu*\n\nTea\\.\\.\\.\\.2\n\nCoffee\\.\\.\\.\\.3\n\nCake\\.\\.\\.\\.4\n\n*Drinks*\n\nAsk us.\n";
    assert!(found(menu).iter().all(|f| f.0 != Meant::Contents));
}
