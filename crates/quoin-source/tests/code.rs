//! Code among the words and on lines of its own (issue #506).

use quoin_source::{Config, Document, EditError, Inline};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

/// The document after code is put in at `|`, with `|` where the cursor goes.
#[track_caller]
fn put(src: &str, text: &str, language: Option<&str>, lines: bool) -> String {
    let at = src.find('|').unwrap();
    let mut doc = open(&src.replacen('|', "", 1));
    let (patch, caret) = doc.write_code(at, text, language, lines).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    out
}

/// The document after its first code is changed.
#[track_caller]
fn change(src: &str, text: &str, language: Option<&str>, lines: bool) -> (String, String) {
    let mut doc = open(src);
    let view = doc.view();
    let raw = |i: &Inline| match i {
        Inline::Raw { text, range, .. } => Some((text.clone(), range.clone())),
        _ => None,
    };
    let find = |d: &Document| d.view().iter().flat_map(|b| &b.inlines).find_map(raw);
    assert!(!view.is_empty());
    let (_, range) = find(&doc).unwrap();
    let patch = doc.change_code(range, text, language, lines).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let (now, _) = find(&doc).unwrap();
    (doc.source().to_string(), now)
}

#[test]
fn code_goes_among_the_words() {
    assert_eq!(
        put("Use | now.\n", "ls -l", None, false),
        "Use `ls -l`| now.\n"
    );
    assert_eq!(
        put("Type |.\n", "a `b`", None, false),
        "Type ``` a `b` ```|.\n"
    );
    // Nothing is no code.
    let none = open("One.\n").write_code(4, " \n", None, false);
    assert_eq!(none.unwrap_err(), EditError::WrongKind);
}

#[test]
fn code_goes_on_lines_of_its_own() {
    let made = put(
        "One.\n\n|\n\nTwo.\n",
        "\nls -l\n\ncd ..  \n\n",
        Some("Bash"),
        true,
    );
    assert_eq!(made, "One.\n\n```bash\nls -l\n\ncd ..\n```\n\n|\n\nTwo.\n");
    // With more than one line it always has them, and splits what it is in.
    let made = put("One | two.\n", "a\nb", None, false);
    assert!(made.contains("\n\n```\na\nb\n```\n\n"), "{made}");
    // A fence in it, as in a text about Markdown.
    let made = put("|\n", "```\nx\n```", Some("no name"), true);
    assert!(made.starts_with("````\n```\nx\n```\n````"), "{made}");
}

#[test]
fn code_goes_in_the_step_it_belongs_to() {
    let made = put("+ Type | this:\n+ Next.\n", "ls\n\n  cd", None, true);
    assert_eq!(
        made,
        "+ Type  this:\n\n  ```\n  ls\n\n    cd\n  ```|\n+ Next.\n"
    );
    let made = put("+ Type:| \n+ Next.\n", "ls", None, true);
    assert_eq!(made, "+ Type:\n\n  ```\n  ls\n  ```|\n+ Next.\n");
    let made = put("- One\n  + |\n- Two\n", "ls", Some("sh"), true);
    assert_eq!(made, "- One\n  + ```sh\n    ls\n    ```|\n- Two\n");
    // What is typed after it goes under it, and it can be taken out.
    let doc = open("+ One\n\n  ```\n  ls\n  ```\n+ Two\n");
    let end = doc.source().find("\n+ Two").unwrap();
    let mut typed = doc.clone();
    typed.apply(&doc.insert_text(end, "So").unwrap()).unwrap();
    assert_eq!(
        typed.source(),
        "+ One\n\n  ```\n  ls\n  ```\n\n  So\n+ Two\n"
    );
    let mut out = doc.clone();
    let start = doc.source().find("```").unwrap();
    out.apply(&doc.delete_range(start..end).unwrap()).unwrap();
    assert_eq!(out.source(), "+ One\n+ Two\n");
}

#[test]
fn code_is_changed_where_it_stands() {
    let (made, now) = change("Use `ls` now.\n", "cat", None, false);
    assert_eq!((made.as_str(), now.as_str()), ("Use `cat` now.\n", "cat"));
    let (made, now) = change("```sh\nls\n```\n", "ls\n  cd", Some("c++"), true);
    assert_eq!(made, "```cpp\nls\n  cd\n```\n");
    assert_eq!(now, "ls\n  cd");
    // In an item of a list it goes in with the words.
    let (made, now) = change(
        "- One\n  - ```sh\n    ls\n    ```\n- Two\n",
        "a\n\n  b",
        None,
        true,
    );
    assert_eq!(made, "- One\n  - ```\n    a\n\n      b\n    ```\n- Two\n");
    assert_eq!(now, "a\n\n  b");
    let doc = open("Use *ls* now.\n");
    let not = doc.change_code(4..8, "x", None, false);
    assert_eq!(not.unwrap_err(), EditError::WrongKind);
}

/// The pages have what is typed after lines of code under them.
#[test]
fn words_after_lines_of_code_go_under_them() {
    let typed = |src: &str, text: &str| {
        let at = src.find('|').unwrap();
        let mut doc = open(&src.replacen('|', "", 1));
        let patch = doc.insert_text(at, text).unwrap();
        doc.apply(&patch).unwrap();
        doc.source().to_string()
    };
    let code = "```sh\nls\n```";
    assert_eq!(
        typed(&format!("{code}|\n\nEnd.\n"), "- Hi"),
        format!("{code}\n\n\\- Hi\n\nEnd.\n")
    );
    assert_eq!(typed(&format!("{code}|"), "H"), format!("{code}\n\nH"));
    // A space is nothing yet, and code among words is one of them.
    assert_eq!(typed(&format!("{code}|\n"), " "), format!("{code} \n"));
    assert_eq!(typed("See `ls`|\n", "H"), "See `ls`H\n");
}
