// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Word file that Quoin wrote comes home with changes in it (#278).

mod common;

use std::io::{Cursor, Read, Write};

use common::Folder;
use quoin_compile::{Compiler, Location, Remark, Said};
use quoin_import::returned;
use quoin_source::{Config, Document, Found, Proposal, Why, come_home};
use zip::write::SimpleFileOptions;

const MAIN: &str = r##"= The quay

The *old* quay is "closed"#footnote[Since May 1951, by order.] in winter, and
all of it is under water at high tide.

- Mind the step
- Mind the gap

Nobody swims there now.

#figure(
  table(columns: 2, [Boats], [Ten], [Nets], [Forty]),
  caption: [What is left],
) <left>

The end is $x^2$ as @left says.
"##;

/// `text` as Quoin sends it to Word.
fn sent(text: &str, remarks: &[Remark]) -> Vec<u8> {
    let folder = Folder::new();
    folder.write("main.typ", text.as_bytes());
    let location = Location::find(&folder.path("")).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    compiler.export_with_remarks(remarks).unwrap()
}

/// `file` with its main part changed.
fn with(file: &[u8], part: &str, change: impl Fn(String) -> String) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..old.len() {
        let mut f = old.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        if name == part {
            bytes = change(String::from_utf8(bytes).unwrap()).into_bytes();
        }
        new.start_file(name, SimpleFileOptions::default()).unwrap();
        new.write_all(&bytes).unwrap();
    }
    new.finish().unwrap().into_inner()
}

const ADA: &str = r#"w:id="90" w:author="Ada" w:date="2026-12-24T10:00:00Z""#;

fn added(words: &str) -> String {
    format!(r#"<w:ins {ADA}><w:r><w:t xml:space="preserve">{words}</w:t></w:r></w:ins>"#)
}

fn gone(words: &str) -> String {
    format!(
        r#"<w:del {ADA}><w:r><w:delText xml:space="preserve">{words}</w:delText></w:r></w:del>"#
    )
}

/// Puts `new` where `words` are, which must be inside one run.
fn swap(xml: &str, words: &str, new: &str) -> String {
    let at = xml
        .find(words)
        .unwrap_or_else(|| panic!("no {words} in {xml}"));
    let start = xml[..at].rfind("<w:r>").unwrap();
    let text = xml[..at].rfind("<w:t").unwrap();
    let text_end = text + xml[text..].find('>').unwrap() + 1;
    let close = at + xml[at..].find("</w:t>").unwrap();
    let end = at + xml[at..].find("</w:r>").unwrap() + "</w:r>".len();
    let run = |inside: &str| {
        let head = &xml[start..text];
        let tail = &xml[close + "</w:t>".len()..end];
        format!(r#"{head}<w:t xml:space="preserve">{inside}</w:t>{tail}"#)
    };
    format!(
        "{}{}{new}{}{}",
        &xml[..start],
        run(&xml[text_end..at]),
        run(&xml[at + words.len()..close]),
        &xml[end..]
    )
}

/// Marks the end of the paragraph `words` are in as added or taken out.
fn end_of(xml: &str, words: &str, change: &str) -> String {
    let at = xml.find(words).unwrap();
    let start = xml[..at].rfind("<w:p>").unwrap() + "<w:p>".len();
    let mark = format!("<w:rPr><w:{change} {ADA}/></w:rPr>");
    match xml[start..].strip_prefix("<w:pPr>") {
        Some(rest) => {
            let close = start + "<w:pPr>".len() + rest.find("</w:pPr>").unwrap();
            format!("{}{mark}{}", &xml[..close], &xml[close..])
        }
        None => format!("{}<w:pPr>{mark}</w:pPr>{}", &xml[..start], &xml[start..]),
    }
}

fn document(text: &str) -> Document {
    Document::open(text, Config::default())
}

/// What comes home to `now`, when `MAIN` was sent out and changed.
fn home(now: &str, change: impl Fn(String) -> String) -> Found {
    let theirs = with(&sent(MAIN, &[]), "word/document.xml", change);
    back(now, &theirs)
}

/// `text` sent out, changed and brought back with all of it taken.
fn round(text: &str, change: impl Fn(String) -> String) -> String {
    let theirs = with(&sent(text, &[]), "word/document.xml", change);
    let found = back(text, &theirs);
    assert!(found.changes.iter().all(|c| c.why.is_none()), "{found:#?}");
    taken(text, &found)
}

fn back(now: &str, theirs: &[u8]) -> Found {
    let theirs = returned(theirs.to_vec()).unwrap().text;
    let own = returned(sent(now, &[])).unwrap().text;
    come_home(&[("main.typ".into(), &document(now))], &theirs, &own)
}

fn line(p: &Proposal) -> String {
    let what = match (p.joins, &p.why) {
        (true, _) => " joins",
        (_, Some(Why::NoParagraph)) => " no paragraph",
        (_, Some(Why::Changed)) => " changed since",
        (_, Some(Why::Structure)) => " structure",
        (_, Some(Why::Made)) => " made",
        _ => "",
    };
    format!("{}: -{}- +{}+{what}", p.by, p.removed, p.added)
}

fn lines(found: &Found) -> Vec<String> {
    found.changes.iter().map(line).collect()
}

/// `now` with everything taken that can be.
fn taken(now: &str, found: &Found) -> String {
    let takes: Vec<_> = found
        .changes
        .iter()
        .filter_map(|c| c.take.clone())
        .collect();
    let mut doc = document(now);
    let patch = doc.take(&takes).unwrap();
    doc.apply(&patch).unwrap();
    doc.to_source()
}

fn edit_words(xml: String) -> String {
    let xml = swap(&xml, "old", &(gone("old") + &added("new")));
    let xml = swap(
        &xml,
        "winter",
        &(gone("wint") + &added("summ") + "<w:r><w:t>er</w:t></w:r>"),
    );
    let xml = swap(&xml, " the gap", &gone(" the gap"));
    let xml = swap(&xml, "Forty", &(gone("Forty") + &added("#1 &amp; few")));
    swap(
        &xml,
        "is left",
        &("<w:r><w:t>is</w:t></w:r>".to_owned()
            + &added(" still")
            + "<w:r><w:t xml:space=\"preserve\"> left</w:t></w:r>"),
    )
}

#[test]
fn a_file_with_nothing_done_to_it_brings_nothing() {
    let found = home(MAIN, |xml| xml);
    assert_eq!(found, Found::default());
}

#[test]
fn tracked_words_can_be_taken() {
    let theirs = with(&sent(MAIN, &[]), "word/document.xml", edit_words);
    let theirs = with(&theirs, "word/footnotes.xml", |xml| {
        swap(&xml, "1951", &(gone("1951") + &added("1952")))
    });
    let found = back(MAIN, &theirs);
    assert_eq!(
        lines(&found),
        [
            "Ada: -old- +new+",
            "Ada: -wint- +summ+",
            "Ada: - the gap- ++",
            "Ada: -Forty- +#1 & few+",
            "Ada: -- + still+",
            "Ada: -1951- +1952+",
        ]
    );
    assert_eq!(found.changes[0].before, "The ");
    let new = taken(MAIN, &found);
    let want = MAIN
        .replace("*old*", "*new*")
        .replace("winter", "summer")
        .replace(" the gap", "")
        .replace("Forty", "\\#1 & few")
        .replace("is left]", "is still left]")
        .replace("1951", "1952");
    assert_eq!(new, want);

    // Bringing the same file home again has nothing more to say.
    let again = back(&new, &theirs);
    assert_eq!(lines(&again), [""; 0]);
    assert_eq!(again.had, 6);
}

#[test]
fn what_a_term_means_can_be_taken() {
    let text = "/ Bar: the bank of sand at the mouth of a harbour.\n/ Limit: the wind above which a boat stays in.\n";
    let new = round(text, |xml| {
        let xml = swap(&xml, "the bank", &(gone("the bank") + &added("a bank")));
        swap(&xml, "Limit", &(gone("Limit") + &added("The limit")))
    });
    let want = text.replace("the bank", "a bank");
    assert_eq!(new, want.replace("Limit", "The limit"));
}

#[test]
fn what_the_document_makes_itself_is_not_said_to_have_changed() {
    let found = home(MAIN, |xml| {
        let at = xml.find("The end is").unwrap();
        let (before, after) = xml.split_at(at);
        before.to_owned()
            + &swap(
                after,
                "Table\u{a0}1",
                &(gone("Table\u{a0}1") + &added("Table 2")),
            )
    });
    assert_eq!(lines(&found), ["Ada: -Table\u{a0}1- +Table 2+ made"]);
}

#[test]
fn a_change_beside_what_the_document_makes_comes_home_once() {
    let text = "#set heading(numbering: \"1.\")\n\n#outline()\n\n= The quay\n\n#figure(table(columns: 1, [Boats]), caption: [Four of the boats]) <left>\n\nIn @left the wind sets the pace, as @left says.\n";
    let theirs = with(&sent(text, &[]), "word/document.xml", |xml| {
        // The heading, and not its line in the contents.
        let at = xml.find("Heading1").unwrap();
        let (contents, rest) = xml.split_at(at);
        // Another program may write the number of the page as plain words.
        let contents = contents.replace(">The quay<", ">The quay 7<");
        let rest = swap(rest, "The quay", &(gone("The quay") + &added("The jetty")));
        let rest = swap(&rest, "Four", &(gone("Four") + &added("Five")));
        let rest = swap(&rest, "sets", &(gone("sets") + &added("made")));
        contents + &swap(&rest, "says", &(gone("says") + &added("said")))
    });
    let found = back(text, &theirs);
    let new = taken(text, &found);
    let want = text.replace("The quay", "The jetty");
    let want = want.replace("Four of", "Five of").replace("sets", "made");
    assert_eq!(new, want.replace("says", "said"));
    let again = back(&new, &theirs);
    assert_eq!(lines(&again), [""; 0]);
    assert_eq!(again.had, 4);
}

#[test]
fn the_document_may_have_moved_on() {
    let now = MAIN
        .replace("The *old* quay", "The very *old* stone quay")
        .replace("winter", "autumn")
        .replace("Nobody swims there now.\n\n", "")
        .replace("= The quay\n", "= The quay\n\nA new start.\n");
    let found = home(&now, |xml| {
        let xml = swap(&xml, "swims", &(gone("swims") + &added("sails")));
        edit_words(xml)
    });
    let all = lines(&found);
    assert_eq!(all[0], "Ada: -old- +new+");
    assert_eq!(all[1], "Ada: -wint- +summ+ changed since");
    assert!(
        all.contains(&"Ada: -swims- +sails+ no paragraph".into()),
        "{all:?}"
    );
    let new = taken(&now, &found);
    assert!(new.contains("The very *new* stone quay"), "{new}");
    assert!(new.contains("in autumn"), "{new}");
}

#[test]
fn whole_paragraphs_come_and_go() {
    let theirs = with(&sent(MAIN, &[]), "word/document.xml", |xml| {
        // Enter at the end of one, and a new one written.
        let more = |words: &str| format!("<w:p><w:pPr></w:pPr>{}</w:p>", added(words));
        let after = |xml: &str, words: &str, new: &str| {
            let at = xml.find(words).unwrap();
            let end = at + xml[at..].find("</w:p>").unwrap() + "</w:p>".len();
            format!("{}{new}{}", &xml[..end], &xml[end..])
        };
        let xml = end_of(&xml, "high tide", "ins");
        let xml = after(
            &xml,
            "high tide",
            &(end_of(&more("One *more*."), "One", "ins") + &more("And another.")),
        );
        let xml = swap(
            &xml,
            "Nobody swims there now.",
            &gone("Nobody swims there now."),
        );
        let xml = end_of(&xml, "Nobody", "del");
        end_of(&xml, "Mind the step", "del")
    });
    let found = back(MAIN, &theirs);
    assert_eq!(
        lines(&found),
        [
            "Ada: -- +\nOne *more*.\nAnd another.+",
            "Ada: -- ++ joins",
            "Ada: -Nobody swims there now.- ++",
        ]
    );
    assert!(found.changes.iter().all(|c| c.why.is_none()), "{found:#?}");
    let want = MAIN
        .replace(
            "high tide.\n",
            "high tide.\n\nOne \\*more\\*.\n\nAnd another.\n",
        )
        .replace("Nobody swims there now.\n\n", "");
    let new = taken(MAIN, &found);
    assert_eq!(new, want.replace("step\n- Mind", "step Mind"));
    let again = back(&new, &theirs);
    assert_eq!((lines(&again), again.had), (vec![], 3));
}

#[test]
fn changes_without_tracking_are_found_too() {
    let found = home(MAIN, |xml| {
        xml.replace("Nobody swims there now.", "Nobody sails there today.")
            .replace("Mind the step", "Mind the steps")
    });
    assert_eq!(
        lines(&found),
        [": -step- +steps+", ": -swims- +sails+", ": -now- +today+",]
    );
    let new = taken(MAIN, &found);
    assert!(new.contains("- Mind the steps\n"), "{new}");
    assert!(new.contains("Nobody sails there today."), "{new}");
}

#[test]
fn comments_come_home_to_their_words() {
    let on = |words: &str, text: &str| {
        let at = MAIN.find(words).unwrap();
        Remark {
            file: "main.typ".into(),
            at: Some((at, at + words.len())),
            quote: words.into(),
            resolved: false,
            messages: vec![Said {
                author: "Ben".into(),
                at: String::new(),
                text: text.into(),
            }],
        }
    };
    let file = sent(
        MAIN,
        &[
            on("swims", "Really?"),
            on("The quay", "Which?"),
            on("Ten", "Eleven"),
            on("old* quay", "How old?"),
        ],
    );
    let back = returned(with(&file, "word/document.xml", edit_words)).unwrap();
    let said: Vec<&str> = (back.remarks.iter())
        .map(|r| r.messages[0].text.as_str())
        .collect();
    assert_eq!(said, ["Really?", "Which?", "Eleven", "How old?"]);
    let now = MAIN.replace("Nobody swims there", "But nobody ever swims in there");
    let own = returned(sent(&now, &[])).unwrap().text;
    let found = come_home(&[("main.typ".into(), &document(&now))], &back.text, &own);
    let words: Vec<&str> = (found.comments.iter())
        .map(|c| &now[c.clone().unwrap().1])
        .collect();
    assert_eq!(words, ["swims", "The quay", "Ten", "old* quay"]);
}

#[test]
fn what_is_nested_under_an_item_taken_out_stays() {
    let list = "Before.\n\n- Fruit\n  - Apples\n    - Red ones\n  - Pears\n- Bread\n";
    let new = round(list, |xml| {
        end_of(&swap(&xml, "Fruit", &gone("Fruit")), "Fruit", "del")
    });
    assert_eq!(new, "Before.\n\n- Apples\n  - Red ones\n- Pears\n- Bread\n");
    let new = round(list, |xml| {
        ["Fruit", "Apples", "Red ones"]
            .iter()
            .fold(xml, |xml, w| end_of(&swap(&xml, w, &gone(w)), w, "del"))
    });
    assert_eq!(new, "Before.\n\n- Pears\n- Bread\n");
}

#[test]
fn words_can_go_from_the_middle_of_one_paragraph_into_the_next() {
    let new = round("One two three.\n\nFour five.\n\nSix.\n", |xml| {
        let xml = end_of(&xml, "two three.", "del");
        let xml = swap(&xml, " two three.", &gone(" two three."));
        swap(&xml, "Four", &gone("Four"))
    });
    assert_eq!(new, "One five.\n\nSix.\n");
}

#[test]
fn a_comment_may_end_after_the_last_paragraph() {
    let remark = Remark {
        file: "main.typ".into(),
        at: Some((9, 13)),
        quote: "last".into(),
        resolved: false,
        messages: vec![Said {
            author: "Ben".into(),
            at: String::new(),
            text: "Is it?".into(),
        }],
    };
    let text = "One. The last words.\n";
    let file = with(&sent(text, &[remark]), "word/document.xml", |xml| {
        let at = xml.find("<w:commentRangeEnd").unwrap();
        let end = at + xml[at..].find("/>").unwrap() + 2;
        let last = xml.rfind("</w:p>").unwrap() + "</w:p>".len();
        let mark = &xml[at..end];
        format!("{}{}{mark}{}", &xml[..at], &xml[end..last], &xml[last..])
    });
    let read = returned(file).unwrap().text;
    let found = come_home(&[("main.typ".into(), &document(text))], &read, &read);
    let place = found.comments[0].clone().unwrap().1;
    assert_eq!(&text[place], "last words.");
}

#[test]
fn a_comment_at_a_point_is_on_the_word_beside_it() {
    let text = "One two *bold* three (four).\n";
    for (point, word) in [("bold", "two"), ("three", "three"), ("four", "(four")] {
        let at = text.find(point).unwrap();
        let remark = Remark {
            file: "main.typ".into(),
            at: Some((at, at + point.len())),
            quote: point.into(),
            resolved: false,
            messages: vec![Said {
                author: "Ben".into(),
                at: String::new(),
                text: "Here.".into(),
            }],
        };
        // Word puts both marks in one place when nothing was selected.
        let file = with(&sent(text, &[remark]), "word/document.xml", |xml| {
            let past = |at: usize| at + xml[at..].find("/>").unwrap() + 2;
            let start = past(xml.find("<w:commentRangeStart").unwrap());
            let end = xml.find("<w:commentRangeEnd").unwrap();
            let (words, mark) = (&xml[start..end], &xml[end..past(end)]);
            format!("{}{mark}{words}{}", &xml[..start], &xml[past(end)..])
        });
        let read = returned(file).unwrap().text;
        let found = come_home(&[("main.typ".into(), &document(text))], &read, &read);
        let place = found.comments[0].clone().unwrap().1;
        assert_eq!(&text[place], word, "before {point}");
    }
}

#[test]
fn a_comment_whose_words_are_gone_comes_back_as_it_was_said() {
    let remark = Remark {
        file: "main.typ".into(),
        at: None,
        quote: "gone\nfor good".into(),
        resolved: false,
        messages: vec![Said {
            author: "Ben".into(),
            at: String::new(),
            text: "Why?\nTell me.".into(),
        }],
    };
    let file = sent("Words.\n", &[remark]);
    let said = &returned(file).unwrap().remarks[0].messages[0];
    assert_eq!(said.text, "Why?\nTell me.");
}

#[test]
fn an_index_that_word_made_again_is_not_a_change() {
    let text = "One two three.\n";
    let file = with(&sent(text, &[]), "word/document.xml", |xml| {
        let line = "<w:p><w:pPr><w:pStyle w:val=\"Index1\"/></w:pPr><w:r><w:t>harbour, 7</w:t></w:r></w:p>";
        let at = xml
            .find("<w:sectPr")
            .unwrap_or(xml.find("</w:body>").unwrap());
        format!("{}{line}{}", &xml[..at], &xml[at..])
    });
    let read = returned(file).unwrap().text;
    let own = returned(sent(text, &[])).unwrap().text;
    let found = come_home(&[("main.typ".into(), &document(text))], &read, &own);
    assert!(found.changes.is_empty(), "{:?}", found.changes);
}

#[test]
fn a_change_beside_a_mark_comes_back() {
    let marks =
        "harbour#index-mark(\"harbour\") and WRP#glossary-mark(\"WRP\", [World Risk Poll]) here";
    let text = format!("The {marks} now.\n");
    let sent = sent("The harbour and WRP here now.\n", &[]);
    let own = returned(sent.clone()).unwrap().text;
    let file = with(&sent, "word/document.xml", |xml| {
        xml.replace("WRP here now", "WRP there now")
    });
    let read = returned(file).unwrap().text;
    let doc = document(&text);
    let found = come_home(&[("main.typ".into(), &doc)], &read, &own);
    assert_eq!(found.changes.len(), 1, "{:?}", found.changes);
    let said = format!("{:?}", found.changes);
    assert!(said.contains("there") && !said.contains("World"), "{said}");
}

#[test]
fn a_change_in_a_clause_comes_home() {
    let text = format!(
        "#set heading(numbering: \"1.1\")\n{}\n= Payment\n\n#set enum(full: true, numbering: {})\n\n+ The Buyer pays:\n  + within ten days, and <days>\n  + in coins.\n+ After the days in @days it pays twice.\n",
        quoin_source::ITEMS,
        quoin_source::CLAUSES
    );
    let changed = round(&text, |xml| {
        let new = gone("ten") + &added("twenty");
        swap(&xml, "ten", &new)
    });
    assert_eq!(changed, text.replace("ten days", "twenty days"));
    assert_eq!(round(&text, |xml| xml), text);
}

/// `xml` with the `tag` that has `words` in it once more under itself, as
/// `change` makes it.
fn again(xml: &str, tag: &str, words: &str, change: impl Fn(String) -> String) -> String {
    let at = xml.find(words).unwrap();
    let open = [format!("<w:{tag}>"), format!("<w:{tag} ")];
    let start = open.iter().filter_map(|o| xml[..at].rfind(o.as_str()));
    let start = start.max().unwrap();
    let close = format!("</w:{tag}>");
    let end = at + xml[at..].find(&close).unwrap() + close.len();
    let new = change(xml[start..end].to_owned());
    format!("{}{new}{}", &xml[..end], &xml[end..])
}

#[test]
fn new_bullets_paragraphs_and_rows_come_without_tracking() {
    let theirs = with(&sent(MAIN, &[]), "word/document.xml", |xml| {
        let xml = again(&xml, "p", "Mind the gap", |p| {
            p.replace("the gap", "the *dog*")
        });
        let xml = again(&xml, "p", "Mind the *dog*", |p| p.replace("*dog*", "cat"));
        let xml = again(&xml, "p", "Nobody swims", |p| {
            p.replace("Nobody swims there now.", "The harbour master has a list.")
        });
        // Two rows, of which one has a cell that reads like the one over it.
        let xml = again(&xml, "tr", "Boats", |r| r.replace("Boats", "Buoys"));
        again(&xml, "tr", "Buoys", |r| {
            r.replace("Buoys", "Cranes").replace("Ten", "Two #1")
        })
    });
    let found = back(MAIN, &theirs);
    assert_eq!(
        lines(&found),
        [
            ": -- +\nMind the *dog*\nMind the cat+",
            ": -- +\nThe harbour master has a list.+",
            ": -- +Buoys | Ten\nCranes | Two #1+",
        ]
    );
    assert!(found.changes.iter().all(|c| c.why.is_none()), "{found:#?}");
    assert!(found.changes[2].row && !found.changes[0].row);
    let new = taken(MAIN, &found);
    let want = MAIN
        .replace(
            "- Mind the gap\n",
            "- Mind the gap\n- Mind the \\*dog\\*\n- Mind the cat\n",
        )
        .replace(
            "there now.\n",
            "there now.\n\nThe harbour master has a list.\n",
        );
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let table =
        "table(columns: 2, [Boats], [Ten], [Buoys], [Ten], [Cranes], [Two \\#1], [Nets], [Forty])";
    assert_eq!(
        words(&new),
        words(&want).replace("table(columns: 2, [Boats], [Ten], [Nets], [Forty])", table)
    );
    // With them made there is nothing new.
    assert_eq!(lines(&back(&new, &theirs)), Vec::<String>::new());
}

#[test]
fn a_new_first_row_that_word_kept_track_of_can_be_taken() {
    let theirs = with(&sent(MAIN, &[]), "word/document.xml", |xml| {
        // Under the first, and that goes under it.
        let row = |r: String| {
            let r = r.replacen(
                "<w:tr>",
                &format!("<w:tr><w:trPr><w:ins {ADA}/></w:trPr>"),
                1,
            );
            let r = swap(&r, "Boats", &added("Sails"));
            swap(&r, "Ten", &added("Six"))
        };
        again(&xml, "tr", "Boats", row)
    });
    let found = back(MAIN, &theirs);
    assert_eq!(lines(&found), ["Ada: -- +Sails | Six+"]);
    let new = taken(MAIN, &found);
    assert!(new.contains("[Ten], [Sails], [Six], [Nets]"), "{new}");
    let again = back(&new, &theirs);
    assert_eq!((lines(&again), again.had), (vec![], 1));
}

#[test]
fn words_that_look_different_are_told_of() {
    let bold = |xml: String| {
        let run = "<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">";
        swap(
            &xml,
            "swims there",
            &format!("{run}swims there</w:t></w:r>"),
        )
    };
    let found = home(MAIN, bold);
    assert_eq!(found.looks, ["swims there"]);
    assert_eq!(lines(&found), Vec::<String>::new());
    assert!(home(MAIN, |xml| xml).looks.is_empty());
}
