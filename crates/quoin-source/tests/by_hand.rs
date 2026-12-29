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

/// As most colleges ask for (#544).
#[test]
fn an_essay_gets_its_title_and_the_name_of_its_list_of_works() {
    let long = "The harbour was built in 1840, and its trade changed the town more than any law did, as many wrote then.";
    let essay = |top: &str| {
        format!(
            "{top}#align(center)[Herring and Law]\n\n{long}\n\n*The Law*\n\n{long}\n\n#align(center)[Works Cited]\n\nOkoro, Ngozi. _Fishwives_. 2004.\n"
        )
    };
    let meant = |source: &str| -> Vec<_> {
        let all = found(source).into_iter();
        all.map(|(what, words, _)| (what, words)).collect()
    };
    let one = |what, words: &str| (what, words.to_string());
    let all = [
        one(Meant::Title, "Herring and Law"),
        one(Meant::Heading(1), "The Law"),
        one(Meant::Heading(1), "Works Cited"),
    ];
    assert_eq!(meant(&essay("")), all);
    assert_eq!(meant(&essay("Rosa Vale\n\nHIST 204\n\n9 May\n\n")), all);
    // Several lines in the middle are a letterhead or a cover.
    let cover = essay("#align(center)[The Harbour Trust]\n\n");
    assert_eq!(meant(&cover), all[1..]);
}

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
#set document(title: "HARBOUR USERS")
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

#[test]
fn numbers_with_a_tab_and_lines_further_in_are_seen() {
    let item = |words: &str| format!("#hanging-indent[{words}]\n\n");
    let source = [
        "The harbour users met in December.\n\n".to_string(),
        item("*1\\.*\\u{9}*Minutes of the last meeting*"),
        "These were agreed.\n\n".into(),
        item("*2\\.*\\u{9}*Any other business*"),
        item("a)\\u{9}Rosa asked for a new notice board."),
        item("b)\\u{9}The slipway is slippery."),
        item("Rosa Vale. _Tides_. Quay Press."),
    ]
    .concat();
    let styles = "#let hanging-indent(body) = block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() })\n";
    let open = || {
        let mut doc = Document::open(source.clone(), Config::default());
        doc.use_own_styles(styles);
        doc
    };
    let mut doc = open();
    let what: Vec<_> = doc.by_hand().into_iter().map(|f| f.what).collect();
    assert_eq!(
        what,
        [
            Meant::HeadingNumbers,
            Meant::Heading(1),
            Meant::Heading(1),
            Meant::Numbers
        ]
    );
    let patch = doc.make_real(&[0, 1, 2, 3]).unwrap();
    doc.apply_locked(&patch).unwrap();
    let made = doc.source();
    for part in [
        "\n= Minutes of the last meeting\n",
        "\n= Any other business\n",
        "+ Rosa asked for a new notice board.\n+ The slipway is slippery.\n",
        // A list of sources keeps its style.
        "#hanging-indent[Rosa Vale. _Tides_. Quay Press.]",
    ] {
        assert!(made.contains(part), "{made}");
    }
}

#[test]
fn what_is_in_a_box_of_the_documents_own_is_seen() {
    let source = "= Skills\n\nOne.\n\n#boxed[\n\n*At a glance*\n\nTen years on boats\n\n• One\n\n• Two\n\n]\n\nMore.\n";
    let config = Config {
        paragraph_styles: vec!["boxed".into()],
        ..Config::default()
    };
    let mut doc = Document::open(source, config);
    let all = doc.by_hand();
    let whats: Vec<&Meant> = all.iter().map(|f| &f.what).collect();
    assert_eq!(whats, [&Meant::Heading(2), &Meant::Bullets]);
    let patch = doc.make_real(&[0, 1]).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "= Skills\n\nOne.\n\n#boxed[\n\n== At a glance\n\nTen years on boats\n\n- One\n- Two\n\n]\n\nMore.\n"
    );
}

#[test]
fn a_line_under_each_heading_goes_with_the_headings() {
    let line = "#line(length: 100%)\n\n";
    let head = |words: &str| format!("#text(size: 1.3em)[*{words}*]\n\n");
    let cv = |last: &str| {
        let heads = ["Work", "School", "Skills"].map(head);
        let [one, two, three] = heads;
        format!(
            "#text(size: 2em)[*Jo Marsh*]\n\nBoats.\n\n{one}{line}A.\n\n{two}{line}B.\n\n{three}{last}C.\n"
        )
    };
    let made = tidied(&cv(line), &[]);
    assert!(
        made.contains("#show heading.where(level: 1): set block("),
        "{made}"
    );
    assert!(
        made.ends_with("= Work\n\nA.\n\n= School\n\nB.\n\n= Skills\n\nC.\n"),
        "{made}"
    );
    let coloured = |words: &str, title: &str| {
        let words = words.replace("*]\n", "*]]\n");
        let words = words.replace("#text(size: 2em)", &format!("{title}#text(size: 2em)"));
        words.replace(
            "#text(size: 1.3em)",
            "#text(fill: rgb(\"#1f3864\"))[#text(size: 1.3em)",
        )
    };
    let navy = "#text(fill: rgb(\"#1f3864\"))[";
    let blue = tidied(&coloured(&cv(line), navy), &[]);
    assert!(
        blue.contains("or(title): set text(fill: rgb(\"#1f3864\"))\n"),
        "{blue}"
    );
    assert!(blue.contains("#title[Jo Marsh]"), "{blue}");
    // A smaller one in black goes with them, and a main one does not.
    let with = |more: &str| tidied(&(coloured(&cv(line), navy) + more), &[]);
    assert!(with("\n*Boats*\n\nD.\n").contains("or(title): set text(fill"));
    let black = with("\n#text(size: 1.3em)[*Boats*]\n\nD.\n");
    assert!(!black.contains("or(title)"), "{black}");
    let red = "#text(fill: rgb(\"#c00000\"))[";
    let red = tidied(&coloured(&cv(line), red), &[]);
    assert!(
        red.contains("#title[#text(fill: rgb(\"#c00000\"))[Jo Marsh]]"),
        "{red}"
    );
    assert!(blue.contains("= Work\n\nA."), "{blue}");
    // One without a line would get one.
    let kept = tidied(&cv(""), &[]);
    assert!(!kept.contains("#show"), "{kept}");
    assert!(
        kept.contains("= Work\n\n#line(length: 100%)\n\nA."),
        "{kept}"
    );
}

#[test]
fn a_manuscript_keeps_its_chapters_in_the_middle() {
    let middle = |words: &str| format!("#align(center)[{words}]\n\n");
    let chapter = |n: &str, name: &str| {
        let head = middle(&format!("*Chapter {n}*")) + &middle(name);
        format!("#pagebreak()\n\n{head}Rosa came down.\n\n")
    };
    let front = format!(
        "Jo Marsh \\ 2 Net Lane\n\n#v(9em)\n\n{}{}",
        middle("THE LAMPS"),
        middle("by Jo Marsh")
    );
    let source = front + &chapter("One", "The Steps") + &chapter("Two", "The Boat");
    let made = tidied(&source, &[]);
    assert!(
        made.contains("#show heading.where(level: 1): set align(center)"),
        "{made}"
    );
    assert!(
        made.contains("#title[THE LAMPS]\n\n#align(center)[by Jo Marsh]"),
        "{made}"
    );
    assert!(
        made.contains("= Chapter Two\n\n#align(center)[The Boat]"),
        "{made}"
    );
    // Not where only one of them is.
    let one = source.replacen("#align(center)[*Chapter One*]", "*Chapter One*", 1);
    assert!(!tidied(&one, &[]).contains("where(level: 1)"));
}

/// Issue #547.
const CLAUSES: &str = "*1\\. Purpose*\n\n\
    #hanging-indent[1.1\\u{9}This keeps people\nsafe.]\n\n\
    #hanging-indent[1.2\\u{9}It covers the _stores_.]\n\n\
    *2\\. Who does what*\n\n\
    #hanging-indent[2.1\\u{9}Managers must:]\n\n\
    #hanging-indent-2[(a)\\u{9}know who is out;]\n\n\
    (i) by day;\n\n\
    (ii) by night;\n\n\
    #hanging-indent-2[(b)\\u{9}ring them.]\n\n\
    See 2.1(a). Clauses 1.2 and\n2.2 hold, not 1.2 metres, 1.25 or £1.1.\n\n\
    #hanging-indent[2.2\\u{9}Everyone has a phone.]\n\nEnd.\n";
const HANGING: &str = "#let hanging-indent(body) = block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() })\n\
    #let hanging-indent-2(body) = pad(left: 1.27cm, block(width: 100%, { set par(hanging-indent: 1.27cm); body; parbreak() }))\n\
    #let boxed(body) = block(width: 100%, inset: 8pt, fill: rgb(\"#d9e2f3\"), body)\n";

fn styled(source: &str) -> Document {
    let mut doc = Document::open(source, Config::default());
    doc.use_own_styles(HANGING);
    doc
}

#[test]
fn typed_clauses_count_under_their_headings() {
    let mut doc = styled(CLAUSES);
    let all = doc.by_hand();
    let clauses: Vec<_> = all
        .iter()
        .filter(|f| !matches!(f.what, Meant::Heading(_)))
        .map(|f| (&f.what, &*f.words, f.count))
        .collect();
    assert_eq!(
        clauses,
        [
            (&Meant::HeadingNumbers, "", 2),
            (&Meant::Clauses, "This keeps people\nsafe.", 8),
            (&Meant::Mentions, "2.1(a)", 3)
        ]
    );
    let every: Vec<usize> = (0..all.len()).collect();
    let patch = doc.make_real(&every).unwrap();
    let undo = doc.apply_locked(&patch).unwrap();
    let made = doc.source();
    assert!(
        made.contains("#set enum(full: true, numbering: (..n)"),
        "{made}"
    );
    let (_, words) = made.split_once("= Purpose").unwrap();
    assert_eq!(
        words,
        "\n\n+ This keeps people\n  safe.\n+ It covers the _stores_. <clause-1-2>\n\n\
         = Who does what\n\n+ Managers must:\n  + know who is out; <clause-2-1-a>\n    + by day;\n    \
         + by night;\n  + ring them.\n\nSee @clause-2-1-a. Clauses @clause-1-2 and\n@clause-2-2 hold, not 1.2 metres, 1.25 or £1.1.\n\n2. Everyone has a phone. <clause-2-2>\n\nEnd.\n"
    );
    doc.apply_locked(&undo).unwrap();
    assert_eq!(doc.source(), CLAUSES);

    // The places that name them can stay as they are.
    let mention = all.iter().position(|f| f.what == Meant::Mentions);
    let others = every.iter().copied().filter(|n| Some(*n) != mention);
    let patch = doc.make_real(&others.collect::<Vec<_>>()).unwrap();
    let undo = doc.apply_locked(&patch).unwrap();
    assert!(doc.source().contains("\nSee 2.1(a). Clauses 1.2"));
    doc.apply_locked(&undo).unwrap();

    // With the headings left to count for themselves they stay typed.
    let numbers = (all.iter()).position(|f| f.what == Meant::HeadingNumbers);
    let rest: Vec<usize> = every.into_iter().filter(|n| Some(*n) != numbers).collect();
    let patch = doc.make_real(&rest).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(doc.source().contains("[1.1\\u{9}This"), "{}", doc.source());
}

#[test]
fn clauses_that_do_not_count_on_stay_typed() {
    let gone = CLAUSES.replace("1.2", "1.3");
    let what = |source: &str| -> Vec<Meant> {
        let all = styled(source).by_hand();
        all.into_iter().map(|f| f.what).collect()
    };
    assert!(!what(&gone).contains(&Meant::Clauses));
    // Nor where another list would count as one of them.
    let listed = CLAUSES.replace("End.", "+ One\n+ Two");
    assert!(!what(&listed).contains(&Meant::Clauses));
}

#[test]
fn a_heading_in_a_box_and_dots_that_quoin_draws_are_seen() {
    let dots = "#box(width: 1fr, repeat(gap: 0.2em)[.])";
    let source = format!(
        "*Contents*\n\nVisit {dots} 2\n\nYou {dots} 3\n\n#boxed[#text(size: 1.2em)[*Visit*]]\n\nOne.\n\n\
         #boxed[*You*]\n\n#align(center)[• Two]\n\n#boxed[*Mind* the step.]\n\nThree.\n"
    );
    let mut doc = styled(&source);
    let all = doc.by_hand();
    let what: Vec<&Meant> = all.iter().map(|f| &f.what).collect();
    let heading = Meant::Heading;
    assert_eq!(what, [&Meant::Contents, &heading(1), &heading(2)]);
    let patch = doc.make_real(&[0, 1, 2]).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "#outline()\n\n#boxed[\n\n= Visit\n\n]\n\nOne.\n\n#boxed[\n\n== You\n\n]\n\n\
         #align(center)[• Two]\n\n#boxed[*Mind* the step.]\n\nThree.\n"
    );
}

/// Issue #549.
#[test]
fn the_largest_line_of_a_cover_is_the_title_and_the_others_are_no_headings() {
    let middle = |words: &str| format!("#align(center)[{words}]\n\n");
    let cover = [
        middle("#text(size: 1.6em)[*A Service of Thanksgiving*]"),
        middle("_for the life of_"),
        middle("#text(size: 2em)[*Margaret Vale*]"),
        "#v(4em)\n\n".into(),
        middle("*St Hilda's, Lowport*"),
    ];
    let inside = middle("#text(size: 1.2em)[*Order of service*]") + "All stand.\n\n";
    let source = cover.concat() + "#pagebreak()\n\n" + &inside;
    let want = vec![
        (Meant::Title, "Margaret Vale".into(), 1),
        (Meant::Heading(1), "Order of service".into(), 1),
    ];
    assert_eq!(found(&source), want);
    // The same line on every page is a heading of each.
    let page = middle("#text(size: 2em)[*Part*]") + "Some words.\n\n#pagebreak()\n\n";
    let pages = found(&(page.repeat(2) + &inside));
    let parts = pages.iter().filter(|f| f.0 == Meant::Heading(1)).count();
    assert_eq!(parts, 2, "{pages:?}");
}

/// Issue #549.
#[test]
fn small_capitals_right_under_the_title_are_a_heading_as_those_further_down() {
    let part = |words: &str| {
        format!("#align(center)[#text(size: 1.4em)[*#smallcaps[{words}]*]]\n\nSoup.\n\n")
    };
    let title = "#align(center)[#text(size: 2em)[*The Loft*]]\n\n#align(center)[Open daily]\n\n";
    let source = title.to_string() + &part("To start") + &part("Mains");
    let words: Vec<String> = found(&source).into_iter().map(|f| f.1).collect();
    assert_eq!(words, ["The Loft", "To start", "Mains"]);
    assert!(tidied(&source, &[]).contains("= #smallcaps[Mains]"));
}

/// Issue #551.
#[test]
fn a_heading_that_starts_where_the_others_do_is_seen() {
    let source = "The boats came.\n\n#no-indent[*The Law*]\n\nIt was passed.\n";
    let mut doc = Document::open(source, Config::default());
    doc.use_own_styles("#let no-indent(body) = block(width: 100%, body)\n");
    let patch = doc.make_real(&[0]).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(
        doc.source().contains("\n\n= The Law\n\n"),
        "{}",
        doc.source()
    );
}

/// Issue #552.
#[test]
fn places_that_say_a_table_follow_it() {
    let source = "As Table 1 and Fig. 1 show (not table 2 or Table 1.2), it is so.\n\n\
        *Table 1.* Boats by port\n\n#table(\n  columns: 1,\n  [a],\n)\n\n\
        #image(\"a.png\")\n\nFigure 1: The quay\n\nSee Table~1.\n";
    let all = found(source);
    let said = (Meant::FigureMentions, "Table 1".into(), 3);
    assert!(all.contains(&said), "{all:?}");
    let made = tidied(source, &[]);
    let words = "As @tab-boats-by-port and @fig-the-quay[Fig.] show (not table 2 or Table 1.2), it";
    assert!(made.contains(words), "{made}");
    assert!(made.contains(") <tab-boats-by-port>\n\n"), "{made}");
    assert!(
        made.contains(") <fig-the-quay>\n\nSee @tab-boats-by-port.\n"),
        "{made}"
    );
    // Without its caption a table has no number, so its places stay typed.
    let at = all.iter().position(|f| f.1 == "Boats by port").unwrap();
    let made = tidied(source, &[at]);
    assert!(
        made.contains("As Table 1 and @fig-the-quay[Fig.] show"),
        "{made}"
    );
    // In columns too.
    let boxed = format!("#columns(2, gutter: 2em)[\n\n{source}\n]\n");
    assert!(found(&boxed).contains(&said), "{:?}", found(&boxed));
    // One that counts otherwise is none of them.
    let other = source
        .replace("Table 1.* Boats", "Table 4.* Boats")
        .replace("Table~1", "Table 4");
    assert!(tidied(&other, &[]).contains("See Table 4."));
}

/// Issue #565.
#[test]
fn the_title_of_a_chart_is_no_heading() {
    let chart = "#figure(\n  data-chart(\"/data/boats.csv\", kind: \"column\", x: \"Name\", y: \"North\"),\n  numbering: none,\n  alt: \"Boats\",\n)\n";
    let source = format!(
        "= Boats\n\nHow many there were.\n\n#align(center)[*Boats a day*]\n\n{chart}\n*In winter*\n\nNone went out.\n"
    );
    assert_eq!(found(&source), [(Meant::Heading(2), "In winter".into(), 1)]);
}

#[test]
fn lines_with_a_box_are_a_list_to_tick_off() {
    let text = "□ a needle\n\n□ *2 mm* twine\n\n☑ scissors\n\nAre you well?\n\n□ Yes □ No\n";
    assert_eq!(found(text), [(Meant::Boxes, "a needle".into(), 3)]);
    let made = tidied(text, &[]);
    let (settings, words) = made.split_once("\n\n").unwrap();
    assert!(settings.starts_with("#show list: it =>"), "{made}");
    assert_eq!(
        words,
        "- ☐ a needle\n- ☐ *2 mm* twine\n- ☑ scissors\n\nAre you well?\n\n□ Yes □ No\n"
    );
}
