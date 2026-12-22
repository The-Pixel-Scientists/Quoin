// SPDX-License-Identifier: AGPL-3.0-or-later
//! An assistant's calls over real documents, with the window stood in for.

use super::*;

const MAIN: &str = "#set page(paper: \"a6\")\n#set heading(numbering: \"1.\")\n\n= The plan <plan>\n\nWe start in *May*, see @plan.\n\n#my-thing(1)\n\n- One\n- Two\n";

struct Desk {
    dir: PathBuf,
    documents: Documents,
    assistant: Assistant,
}

impl Desk {
    fn new(name: &str, settings: Settings) -> Self {
        let dir = std::env::temp_dir().join(format!("quoin-mcp-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("chapters")).unwrap();
        fs::write(
            dir.join("main.typ"),
            format!("#let my-thing(n) = [Thing #n]\n{MAIN}"),
        )
        .unwrap();
        fs::write(dir.join("chapters/one.typ"), "= One\n\nHello.\n").unwrap();
        fs::write(dir.join("data.csv"), "secret,1").unwrap();
        let documents = Documents::default();
        documents.put_for_test("main", &dir);
        Self {
            dir,
            documents,
            assistant: Assistant {
                settings: Mutex::new(settings),
                ..Assistant::default()
            },
        }
    }

    /// Calls a tool, with a window that makes the change on `text`.
    fn call_with(&self, tool: &str, args: Value, window: &dyn Fn(&str, Asked)) -> Value {
        self.assistant
            .run(&self.documents, tool, args, &|label, asked| {
                window(label, asked);
                Ok(())
            })
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        self.call_with(tool, args, &|_, _| panic!("asked for a change"))
    }

    /// What a tool gave, which must not be a refusal.
    fn data(&self, tool: &str, args: Value) -> Value {
        let r = self.call(tool, args);
        assert_eq!(r["isError"], false, "{r}");
        r["structuredContent"].clone()
    }

    fn block(&self, text: &str) -> (Value, Value) {
        let read = self.data("read_text", json!({}));
        let all = read["blocks"].as_array().unwrap();
        let b = all.iter().find(|b| b["text"] == text).unwrap();
        (b["block"].clone(), read["revision"].clone())
    }

    fn source(&self) -> String {
        fs::read_to_string(self.dir.join("main.typ")).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const READ: Settings = Settings {
    enabled: true,
    changes: false,
};
const CHANGE: Settings = Settings {
    enabled: true,
    changes: true,
};

fn why(r: &Value) -> &str {
    assert_eq!(r["isError"], true, "{r}");
    r["content"][0]["text"].as_str().unwrap()
}

#[test]
fn switched_off_nothing_is_read_and_changes_have_their_own_switch() {
    let desk = Desk::new("off", Settings::default());
    assert_eq!(why(&desk.call("list_documents", json!({}))), OFF);
    let desk = Desk::new("readonly", READ);
    let r = desk.call("replace_text", json!({"find": "May", "replace": "June"}));
    assert_eq!(why(&r), NO_CHANGES);
    // Changes never outlive the connection.
    assert_eq!(CHANGE.with(Some(false), None).with(Some(true), None), READ);
    assert_eq!(
        Settings::default().with(None, Some(true)),
        Settings::default()
    );
    let calls = desk.assistant.status().calls;
    assert_eq!(calls[0].tool, "replace_text");
    assert_eq!(calls[0].outcome, "Refused");
}

#[test]
fn a_document_is_read_as_blocks_source_pages_and_a_pdf() {
    let desk = Desk::new("read", READ);
    let list = desk.data("list_documents", json!({}));
    assert_eq!(
        list["documents"][0]["files"],
        json!(["chapters/one.typ", "main.typ"])
    );
    // Where it is on the computer stays private.
    assert!(!list.to_string().contains(&*desk.dir.to_string_lossy()));

    let outline = desk.data("read_outline", json!({"document": "main"}));
    assert_eq!(outline["files"][1]["headings"][0]["text"], "The plan");
    assert_eq!(outline["files"][1]["names"][0]["name"], "plan");

    let text = desk.data("read_text", json!({}));
    let all: Vec<_> = text["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["kind"].as_str().unwrap(), b["text"].as_str().unwrap()))
        .collect();
    assert!(
        all.contains(&("paragraph", "We start in May, see @plan.")),
        "{all:?}"
    );
    assert!(all.contains(&("bullet", "One")), "{all:?}");

    let source = desk.data("read_source", json!({"from_line": 5}));
    assert!(source["source"].as_str().unwrap().starts_with("= The plan"));

    let check = desk.data("check_document", json!({}));
    assert_eq!(check["pages"], 1);
    let r = desk.call("page_images", json!({"pages": [1, 9]}));
    assert!(why(&r).contains("1 page"), "{r}");
    let r = desk.call("page_images", json!({}));
    let png = r["content"][1]["data"].as_str().unwrap();
    assert!(png.starts_with("iVBOR"), "not a PNG");
    let r = desk.call("read_pdf", json!({}));
    let pdf = r["content"][1]["resource"]["blob"].as_str().unwrap();
    assert!(pdf.starts_with("JVBER"), "not a PDF");
}

#[test]
fn only_the_documents_typst_files_are_read() {
    let desk = Desk::new("files", READ);
    for file in ["data.csv", "../main.typ", "/etc/passwd", ".git/config"] {
        for tool in ["read_text", "read_source"] {
            why(&desk.call(tool, json!({ "file": file })));
        }
    }
    why(&desk.call("read_text", json!({"document": "other"})));
    why(&desk.call("read_text", json!({"path": "main.typ"})));
}

#[test]
fn a_long_text_comes_in_parts() {
    let desk = Desk::new("long", READ);
    let line = "Words and more words to fill the page with. ".repeat(20);
    let long: String = (0..100).map(|n| format!("{n} {line}\n\n")).collect();
    fs::write(desk.dir.join("chapters/one.typ"), &long).unwrap();
    let (mut from, mut seen) = (json!(0), 0);
    loop {
        let part = desk.data(
            "read_text",
            json!({"file": "chapters/one.typ", "from": from}),
        );
        seen += part["blocks"].as_array().unwrap().len();
        match part.get("next_from") {
            Some(next) => from = next.clone(),
            None => break,
        }
    }
    assert_eq!(seen, 100);
    let part = desk.data("read_source", json!({"file": "chapters/one.typ"}));
    assert!(part["next_from_line"].as_u64().unwrap() > 1);
}

#[test]
fn a_change_is_made_by_the_window_and_is_one_step_of_undo() {
    let desk = Desk::new("change", CHANGE);
    let doc = Mutex::new(EditorDoc::open(&desk.source(), None));
    let window = |label: &str, asked: Asked| {
        assert_eq!((label, asked.file.as_str()), ("main", "main.typ"));
        let mut doc = held(&doc);
        if desk
            .assistant
            .make(asked.id, label, &asked.file, &mut doc)
            .is_ok()
        {
            desk.assistant.kept(asked.id, label, true, false);
        }
    };
    let r = desk.call_with(
        "replace_text",
        json!({"find": "in May", "replace": "in June"}),
        &window,
    );
    assert_eq!(r["isError"], false, "{r}");
    let now = &r["structuredContent"];
    assert_eq!(now["changed"][0]["text"], "We start in June, see @plan.");
    assert_eq!(now["changed"].as_array().unwrap().len(), 1);
    assert_eq!(held(&doc).source(), desk.source().replace("May", "June"));
    // The file is the person's to save.
    assert!(desk.source().contains("May"));

    // The next change can use the revision this one gave.
    let (block, _) = desk.block("One");
    let args = json!({"after": block, "kind": "bullet", "text": "One and a half", "revision": now["revision"]});
    let r = desk.call_with("insert_block", args, &window);
    assert_eq!(
        r["structuredContent"]["changed"][0]["text"],
        "One and a half"
    );
    assert!(
        held(&doc)
            .source()
            .contains("- One\n- One and a half\n- Two")
    );

    let undone = held(&doc).edit(&crate::editor::Edit::Undo).unwrap();
    assert!(undone.assistant);
    let undone = held(&doc).edit(&crate::editor::Edit::Undo).unwrap();
    assert_eq!(undone.source, desk.source());
}

#[test]
fn a_change_to_text_that_moved_or_is_locked_is_refused() {
    let desk = Desk::new("refused", CHANGE);
    let (one, revision) = desk.block("One");
    let edited = desk.source().replace("= The plan", "= A plan");
    let try_on = |text: &str, tool: &str, args: Value| {
        let doc = Mutex::new(EditorDoc::open(text, None));
        let r = desk.call_with(tool, args, &|label, asked| {
            let made = desk
                .assistant
                .make(asked.id, label, &asked.file, &mut held(&doc));
            assert!(made.is_err());
        });
        assert_eq!(held(&doc).source(), text);
        why(&r).to_string()
    };
    let args = json!({"block": one, "revision": revision});
    assert_eq!(try_on(&edited, "delete_block", args), MOVED_ON);
    let locked = MAIN.replace("#my-thing(1)", "#context 1");
    let doc = EditorDoc::open(&locked, None).view(None);
    let at = doc
        .blocks
        .iter()
        .position(|b| b.kind == quoin_source::BlockKindView::Locked && b.range.start > 30)
        .unwrap();
    let args = json!({"block": at, "revision": tools::revision(&locked)});
    assert!(try_on(&locked, "delete_block", args).contains("leaves alone"));
}

#[test]
fn a_change_the_person_typed_over_is_not_called_done() {
    let desk = Desk::new("typed", CHANGE);
    let mut doc = EditorDoc::open(&desk.source(), None);
    let doc = Mutex::new(&mut doc);
    let r = desk.call_with(
        "replace_text",
        json!({"find": "in May", "replace": "in June"}),
        &|label, asked| {
            desk.assistant
                .make(asked.id, label, &asked.file, &mut held(&doc))
                .unwrap();
            // Another window has no say in it.
            desk.assistant.kept(asked.id, "main-2", true, false);
            desk.assistant.kept(asked.id, label, false, false);
        },
    );
    assert_eq!(why(&r), MOVED_ON);
}

#[test]
fn the_apps_folder_is_named_by_its_identifier() {
    let conf: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert_eq!(conf["identifier"], IDENTIFIER);
}

#[test]
fn an_assistant_fills_an_empty_slot() {
    let desk = Desk::new("slots", CHANGE);
    assert_eq!(desk.data("list_slots", json!({}))["slots"], json!([]));

    let shipped = crate::starters::SHIPPED
        .iter()
        .find(|s| s.id == "report")
        .unwrap();
    for (name, text) in shipped.files() {
        let path = desk.dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    desk.documents.put_for_test("main", &desk.dir);

    let list = desk.data("list_slots", json!({}));
    let slot = |name: &str| {
        let all = list["slots"].as_array().unwrap();
        all.iter().find(|s| s["slot"] == name).unwrap().clone()
    };
    let title = slot("title");
    assert_eq!(title["empty"], true, "{title}");
    assert_eq!(title["label"], "Title");
    assert_eq!(slot("body")["empty"], false);
    let read = desk.data("read_text", json!({}));
    let marker = &read["blocks"].as_array().unwrap()[..];
    let marker = marker.iter().find(|b| b["slot"] == "title").unwrap();
    assert_eq!(marker["block"], title["block"]);

    let doc = Mutex::new(EditorDoc::open(&desk.source(), None));
    let r = desk.call_with(
        "insert_block",
        json!({"after": title["block"], "kind": "paragraph", "text": "Safety at work", "revision": list["revision"]}),
        &|label, asked| {
            let mut doc = held(&doc);
            desk.assistant
                .make(asked.id, label, &asked.file, &mut doc)
                .unwrap();
            desk.assistant.kept(asked.id, label, true, false);
        },
    );
    assert_eq!(r["isError"], false, "{r}");
    let source = held(&doc).source().to_string();
    let filled = source.split("#slot(\"subtitle\")").next().unwrap();
    assert!(
        filled.contains("#slot(\"title\")\n\nSafety at work\n"),
        "{source}"
    );
}
