// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rich text files (issue #575), as Word, TextEdit and WordPad write them,
//! and the odd things that older programs do.

mod common;

use common::{Folder, check};
use quoin_import::{Imported, import};

fn named(name: &str, bytes: &[u8]) -> Result<Imported, String> {
    let folder = Folder::new();
    folder.write(name, bytes);
    import(&folder.path(name))
}

/// What is under the settings of a file with `inside`.
#[track_caller]
fn body(inside: &str) -> String {
    let file = format!("{{\\rtf1\\ansi\\ansicpg1252 {inside}}}");
    let imported = named("a.rtf", file.as_bytes()).unwrap();
    check(&imported);
    let main = imported.main;
    let from = main.rfind("\n#show ").or(main.rfind("\n#set ")).unwrap();
    let after = main[from + 1..].split_once('\n').unwrap().1;
    after.trim().to_string()
}

#[test]
fn what_word_textedit_and_wordpad_write() {
    let files: [(&str, &[u8], &str); 3] = [
        (
            "word",
            include_bytes!("rtf/word.rtf"),
            include_str!("rtf/word.typ"),
        ),
        (
            "mac",
            include_bytes!("rtf/mac.rtf"),
            include_str!("rtf/mac.typ"),
        ),
        (
            "wordpad",
            include_bytes!("rtf/wordpad.rtf"),
            include_str!("rtf/wordpad.typ"),
        ),
    ];
    for (name, file, typ) in files {
        let imported = named(&format!("{name}.rtf"), file).unwrap();
        check(&imported);
        if std::env::var_os("QUOIN_WRITE_SAMPLE").is_some() {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rtf");
            std::fs::write(format!("{folder}/{name}.typ"), &imported.main).unwrap();
        }
        assert_eq!(imported.main, typ, "{name}");
        if name == "word" {
            let said: Vec<_> = (imported.comments.iter())
                .flat_map(|c| &c.messages)
                .map(|m| (m.author.as_str(), m.text.as_str()))
                .collect();
            assert_eq!(said, [("Jo Marsh", "Is this so?")]);
        }
    }
}

#[test]
fn letters_of_every_kind() {
    assert_eq!(
        body(
            "caf\\'e9 \\u8364? \\u-10179?\\u-8704? \\uc2\\u322\\'b3x! a\\~b\\_c\\emdash\\ldblquote d\\rdblquote"
        ),
        "café € 😀 ł! a~b\u{2011}c—“d”"
    );
    // XML has no room for some.
    assert_eq!(body("a\\u-1?\\'01b"), "ab");
    // Russian and Japanese by the font, and pictures in a font of them.
    assert_eq!(
        body(
            "{\\fonttbl{\\f0 Arial;}{\\f1\\fcharset204 Arial;}{\\f2\\fcharset128 Mincho;}{\\f3\\fcharset2 Symbol;}}a \\f1\\'e4\\'e0\\f2  \\'83\\'41 \\f3\\'b3"
        ),
        "a да ア ≥"
    );
    assert_eq!(body("\\{a\\}\\\\ {\\*\\unknown gone}b"), "{a}\\\\ b");
}

#[test]
fn a_look_that_only_the_style_says() {
    // Not every program says it again at each paragraph.
    let styles = "{\\stylesheet{\\s0 Normal;}{\\s1\\sbasedon0\\b\\fs32 heading 1;}{\\s2\\sbasedon0\\qc\\i Motto;}}";
    let body = body(&format!(
        "{styles}\\pard\\s1 Piers\\par\\pard\\s0 A {{\\b strong}} one.\\par\\pard\\s2\\qc\\i Hold fast\\par"
    ));
    assert_eq!(
        body,
        "#import \"/quoin-styles.typ\": motto\n\n= Piers\n\nA *strong* one.\n\n#motto[Hold fast]"
    );
}

#[test]
fn tables_in_tables_and_cells_that_join() {
    let inner = "\\pard\\intbl\\itap2 in\\nestcell ner\\nestcell{\\*\\nesttableprops\\trowd\\cellx1000\\cellx2000\\nestrow}{\\nonesttables\\par}";
    let table = body(&format!(
        "\\trowd\\cellx2000\\cellx4000\\pard\\intbl a\\cell {inner}\\pard\\intbl\\itap1 b\\cell\\row\\pard After"
    ));
    assert!(
        table.contains("[in], [ner]") && table.contains("After"),
        "{table}"
    );
    assert_eq!(
        table.matches("#table(").count() + table.matches(" table(").count(),
        2,
        "{table}"
    );
    // The last row has no sign where it ends.
    let short = body(
        "\\trowd\\cellx2000\\cellx4000\\intbl a\\cell b\\cell\\row\\intbl c\\cell d\\cell\\pard After",
    );
    assert!(short.contains("[c], [d]"), "{short}");
}

#[test]
fn what_another_program_called_doc() {
    let rich = named("a.doc", b"{\\rtf1 Hello\\par}").unwrap();
    assert!(rich.main.ends_with("\nHello\n"), "{}", rich.main);
    let page = named("a.doc", b"<html><body><p>Hello</p></body></html>").unwrap();
    assert!(page.main.ends_with("\nHello\n"), "{}", page.main);
    let old = named("a.doc", &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    assert!(old.unwrap_err().contains("save it as a Word document"));
    // Quoin says so before it asks where to keep the document (issue #584).
    let folder = Folder::new();
    let seen = |name: &str, bytes: &[u8]| {
        folder.write(name, bytes);
        quoin_import::check(&folder.path(name)).err()
    };
    let locked = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    assert!(seen("b.DOC", &locked).unwrap().contains("Word 2003"));
    assert!(seen("b.docx", &locked).unwrap().contains("password"));
    for (name, bytes) in [
        ("c.doc", &b"{\\rtf1 Hello}"[..]),
        ("c.docx", b"PK"),
        ("c.md", b"Hello"),
        ("c.html", b""),
    ] {
        assert_eq!(seen(name, bytes), None, "{name}");
    }
    assert!(quoin_import::check(&folder.path("gone.docx")).is_err());
    let not_one = named("a.rtf", b"Hello").unwrap_err();
    assert!(not_one.contains("not rich text"));
}

#[test]
fn a_file_that_stops_short() {
    let whole = include_bytes!("rtf/word.rtf");
    for end in (6..whole.len()).step_by(whole.len() / 40) {
        let Ok(imported) = named("a.rtf", &whole[..end]) else {
            continue;
        };
        check(&imported);
    }
    assert!(
        named(
            "a.rtf",
            format!("{{\\rtf1{}", "{".repeat(100_000)).as_bytes()
        )
        .is_err()
    );
}
