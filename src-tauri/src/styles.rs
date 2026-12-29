// SPDX-License-Identifier: AGPL-3.0-or-later
//! Styles a person makes while writing (#305): what one is called and how
//! it looks, kept in `quoin-styles.typ` in the document's folder.

use std::io::ErrorKind;
use std::path::Path;

use quoin_source::{Config, STYLES_FILE, StyleLook, own_styles, style_name, with_next, with_style};
use serde::Deserialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, Open, list_files, write_atomic};
use crate::words::words;

/// A style as the window for it has it.
#[derive(Debug, Deserialize)]
pub struct Wanted {
    /// The function's name, for one that is there already.
    name: Option<String>,
    /// What the person calls a new one.
    label: String,
    /// For a whole paragraph, not some words in one.
    paragraph: bool,
    look: StyleLook,
    /// The style that Return goes on with after a paragraph in this, or
    /// `none`, where that is not this one again.
    #[serde(default)]
    next: Option<String>,
}

/// Whether something in the document, its template or Typst itself is
/// called `name` already.
fn taken(open: &Open, config: &Config, name: &str) -> bool {
    let known = |config: &Config| config.template_functions.iter().any(|n| n == name);
    if known(config) || quoin_compile::is_typsts(name) {
        return true;
    }
    let mut own = Config::default();
    for file in list_files(&open.location.root) {
        if file.ends_with(".typ")
            && let Some(source) = open.compiler.source(&file)
        {
            own.add_module_names(&source);
        }
    }
    known(&own)
}

/// What the styles' file says, or nothing when there is none.
fn styles_in(root: &Path) -> Result<String, String> {
    match quoin_compile::read_text(root, STYLES_FILE) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{STYLES_FILE} could not be read: {}", words(e))),
    }
}

/// Keeps `style`, new or changed, and answers its function's name.
fn save(open: &mut Open, style: &Wanted) -> Result<String, String> {
    let root = open.location.root.clone();
    let was = styles_in(&root)?;
    // Written in the Typst view and not saved: the pages show that, and
    // this would go under it.
    if open.compiler.unsaved(STYLES_FILE).is_some_and(|t| t != was) {
        return Err(format!(
            "{STYLES_FILE} has changes that are not saved. Save them, then try again."
        ));
    }
    let name = match &style.name {
        Some(name) => {
            let there = own_styles(&was).into_iter().find(|s| s.name == *name);
            if !there.is_some_and(|s| s.look.is_some() && s.paragraph == style.paragraph) {
                return Err(format!(
                    "This style is not one that Quoin can change. Look in {STYLES_FILE}."
                ));
            }
            name.clone()
        }
        None => {
            let config = open.config();
            let base = style_name(&style.label)
                .ok_or("Give the style a name with a letter or a number in it.")?;
            if own_styles(&was).iter().any(|s| s.name == base) {
                return Err(format!(
                    "There is a style called {} already.",
                    style.label.trim()
                ));
            }
            // Typst has a `quote` and a `term` of its own, and so may the
            // template: a style must not take the place of one.
            (std::iter::once(base.clone()))
                .chain(std::iter::once(format!("{base}-style")))
                .chain((2..).map(|n| format!("{base}-{n}")))
                .find(|name| !taken(open, &config, name))
                .unwrap_or(base)
        }
    };
    let now = with_style(&was, &name, style.paragraph, &style.look);
    let next = style.next.as_deref().filter(|_| style.paragraph);
    let now = with_next(&now, &name, next);
    let path = root.join(STYLES_FILE);
    crate::words::there(&root).map_err(words)?;
    write_atomic(&path, now.as_bytes())
        .map_err(|e| format!("{STYLES_FILE} could not be saved: {}", words(e)))?;
    open.note_own_write(&path, now.as_bytes());
    open.compiler.forget_source(STYLES_FILE);
    for doc in open.editors.values_mut() {
        doc.use_own_styles(&now);
    }
    Ok(name)
}

/// Makes a style, or changes how one looks wherever it is used. Answers
/// the name to put it on words with.
#[tauri::command]
pub fn save_style<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    style: Wanted,
) -> Result<String, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    save(&mut open, &style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Edit, EditorDoc};

    fn wanted(name: Option<&str>, label: &str, paragraph: bool, look: &str) -> Wanted {
        Wanted {
            name: name.map(Into::into),
            label: label.into(),
            paragraph,
            look: serde_json::from_str(look).unwrap(),
            next: None,
        }
    }

    #[test]
    fn return_goes_on_with_the_next_style_and_brings_it_in() {
        // #520.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.typ"), "Plain.\n").unwrap();
        let mut open = Open::for_test(dir.path());
        for (label, next) in [("Speech", None), ("Who", Some("speech"))] {
            let style = Wanted {
                next: next.map(Into::into),
                ..wanted(None, label, true, r#"{"bold":true}"#)
            };
            save(&mut open, &style).unwrap();
        }
        let text = "#import \"/quoin-styles.typ\": who\n\n#who[ROSA]\n";
        let doc = EditorDoc::with(text, open.config());
        open.editors.insert("main.typ".into(), doc);
        let at = text.find("]\n").unwrap();
        let split = Edit::SplitBlock { at };
        let view =
            crate::document::make_edit(&mut open, "main.typ", &[], |doc| doc.edit(&split)).unwrap();
        assert_eq!(
            view.source,
            "#import \"/quoin-styles.typ\": who, speech\n\n#who[ROSA]\n\n#speech[]\n"
        );
        assert_eq!(view.caret, Some(view.source.len() - 2));
        let doc = open.editors.get_mut("main.typ").unwrap();
        assert_eq!(doc.edit(&Edit::Undo).unwrap().source, text);
    }

    #[test]
    fn a_style_is_made_used_and_changed_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let text = "#let aside(body) = body\n\n= One\n\nSome words here.\n";
        std::fs::write(dir.path().join("main.typ"), text).unwrap();
        let mut open = Open::for_test(dir.path());
        let doc = EditorDoc::with(text, open.config());
        open.editors.insert("main.typ".into(), doc);

        let bold = r#"{"bold":true}"#;
        let name = save(&mut open, &wanted(None, "Key finding", true, bold)).unwrap();
        assert_eq!(name, "key-finding");
        let why = save(&mut open, &wanted(None, "Key finding", true, bold)).unwrap_err();
        assert_eq!(why, "There is a style called Key finding already.");
        // What Typst and the document already have keeps its name.
        for (label, name) in [("Quote", "quote-style"), ("Aside", "aside-style")] {
            assert_eq!(
                save(&mut open, &wanted(None, label, false, "{}")).unwrap(),
                name
            );
        }

        let edit = Edit::SetParagraphStyle {
            block: 4,
            last: None,
            selected: None,
            style: Some(name.clone()),
            around: false,
        };
        let view =
            crate::document::make_edit(&mut open, "main.typ", &[], |doc| doc.edit(&edit)).unwrap();
        assert!(view.source.contains("#key-finding[Some words here.]"));
        assert!(
            view.source
                .contains("#import \"/quoin-styles.typ\": key-finding\n")
        );
        assert!(view.styles.paragraph[0].look.as_ref().unwrap().bold);
        assert!(open.compiler.compile(&Default::default()).pages.is_some());
        // One Undo takes the words and the import back.
        let doc = open.editors.get_mut("main.typ").unwrap();
        let back = doc.edit(&Edit::Undo).unwrap();
        assert_eq!(back.source, text);

        let change = wanted(Some("key-finding"), "", true, r##"{"fill":"#eef4fb"}"##);
        save(&mut open, &change).unwrap();
        let view = open.editors["main.typ"].view(None);
        let look = view.styles.paragraph[0].look.clone().unwrap();
        assert_eq!((look.bold, look.fill.as_deref()), (false, Some("#eef4fb")));
        assert!(save(&mut open, &wanted(Some("aside"), "", false, "{}")).is_err());

        // The file is open in the Typst view, with nothing changed in it.
        let there = std::fs::read_to_string(dir.path().join(STYLES_FILE)).unwrap();
        open.compiler.set_source(STYLES_FILE, &there).unwrap();
        save(&mut open, &wanted(None, "Late", false, "{}")).unwrap();
        let read = open.compiler.source(STYLES_FILE).unwrap();
        assert!(read.contains("#let late(body)"), "{read}");
        // And with a change that is not saved yet, which stays.
        open.compiler.set_source(STYLES_FILE, &there).unwrap();
        let why = save(&mut open, &wanted(None, "Later", false, "{}")).unwrap_err();
        assert!(why.contains("not saved"), "{why}");
        assert_eq!(open.compiler.unsaved(STYLES_FILE), Some(&there[..]));
        let disk = std::fs::read_to_string(dir.path().join(STYLES_FILE)).unwrap();
        assert!(disk == read);
    }
}
