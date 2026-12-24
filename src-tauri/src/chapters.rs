// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chapters (issue #207): the files a document is made of. Each is a file
//! under `chapters/`, brought in where it goes with `#include`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use quoin_source::{BlockKind, Config, Counting, Document, counting_at_start, reads};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, Open, inside, list_files, make_edit};
use crate::editor::{Edit, Needs, View};
use crate::files::keep_in;
use crate::search::is_writing;
use crate::zotero::{from_root, made_of};

const FOLDER: &str = "chapters";

/// The most files read to find how lists count.
const MOST_MODULES: usize = 40;

/// A file a person writes in, with its first heading.
#[derive(Debug, Serialize, PartialEq)]
pub struct Chapter {
    pub file: String,
    pub title: Option<String>,
}

/// The document's files as they stand, unsaved text included.
pub(crate) fn texts(open: &Open) -> impl Fn(&str) -> Option<String> {
    let root = open.location.root.clone();
    let unsaved: HashMap<String, String> = open.compiler.all_unsaved().into_iter().collect();
    move |file| match unsaved.get(file) {
        Some(text) => Some(text.clone()),
        None => fs::read_to_string(inside(&root, file).ok()?).ok(),
    }
}

fn title(source: &str) -> Option<String> {
    let doc = Document::open(source, Config::default());
    let first = doc
        .blocks()
        .iter()
        .find(|b| matches!(b.kind, BlockKind::Heading(_)))?;
    let words = doc.plain_text(first.range.clone());
    Some(words.trim().to_string()).filter(|w| !w.is_empty())
}

/// Of these files and their text, those that others import and none includes:
/// a look, or functions, which would print nothing as a chapter (issue #220).
pub(crate) fn imported_only<'a>(
    files: impl Iterator<Item = (&'a str, &'a str)>,
) -> HashSet<String> {
    let mut imported = HashSet::new();
    let mut printed = HashSet::new();
    for (file, source) in files {
        let reads = reads(source);
        imported.extend(reads.imports.iter().filter_map(|m| from_root(file, m)));
        printed.extend(reads.includes.iter().filter_map(|m| from_root(file, m)));
    }
    &imported - &printed
}

/// Puts files in the order the document prints them, the rest after them.
pub(crate) fn in_order(files: &mut [String], main: &str, text: &impl Fn(&str) -> Option<String>) {
    /// Follows what is included, since what is imported prints nothing.
    fn follow(file: &str, text: &impl Fn(&str) -> Option<String>, out: &mut Vec<String>) {
        if out.iter().any(|f| f == file) {
            return;
        }
        out.push(file.to_string());
        for chapter in text(file).map_or(Vec::new(), |t| reads(&t).includes) {
            if let Some(chapter) = from_root(file, &chapter) {
                follow(&chapter, text, out);
            }
        }
    }
    let mut order = Vec::new();
    follow(main, text, &mut order);
    files.sort_by_key(|f| order.iter().position(|o| o == f).unwrap_or(usize::MAX));
}

/// The files a person writes in: the main one, those it is made of in the
/// order they print, and then the ones it does not use.
fn all(open: &Open) -> Vec<Chapter> {
    let text = texts(open);
    let main = &open.location.main;
    let files = list_files(&open.location.root);
    let sources: Vec<(&str, String)> = files
        .iter()
        .filter(|f| f.ends_with(".typ"))
        .filter_map(|f| Some((f.as_str(), text(f)?)))
        .collect();
    let design = imported_only(sources.iter().map(|(f, s)| (*f, s.as_str())));
    let mut files: Vec<String> = files
        .iter()
        .filter(|f| *f == main || (is_writing(f) && !design.contains(*f)))
        .cloned()
        .collect();
    in_order(&mut files, main, &text);
    files
        .into_iter()
        .map(|file| Chapter {
            title: text(&file).as_deref().and_then(title),
            file,
        })
        .collect()
}

/// A file name for a chapter called `name`, in any alphabet, without `.typ`.
fn file_name(name: &str) -> String {
    let words: Vec<String> = name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let short: String = words.join("-").chars().take(48).collect();
    let short = short.trim_end_matches('-');
    // Windows keeps some short names, such as con, for its own use.
    match short.len() {
        0 => "chapter".into(),
        1..=4 if short.is_ascii() && !short.starts_with(|c: char| c.is_ascii_digit()) => {
            format!("chapter-{short}")
        }
        _ => short.into(),
    }
}

/// `file` as the one at `from` names it, both from the top of the folder.
fn named_from(from: &str, file: &str) -> String {
    let up: Vec<&str> = from.split('/').collect();
    let up = &up[..up.len() - 1];
    let down: Vec<&str> = file.split('/').collect();
    let same = up.iter().zip(&down).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; up.len() - same];
    parts.extend(&down[same..]);
    parts.join("/")
}

/// Puts a chapter in the file at `path`: a new one called `chapter`, or the
/// document's file of that name. Where it cannot go in, no file is made.
pub(crate) fn add(
    open: &mut Open,
    path: &str,
    at: usize,
    chapter: &str,
    new: bool,
    appendix: bool,
) -> Result<View, String> {
    let root = open.location.root.clone();
    // The letters would end with this file, and not reach the chapters after it.
    if appendix && path != open.location.main {
        return Err("Appendices start in the main file. Open that, and add this one there.".into());
    }
    let file = if new {
        let name = chapter.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err("A chapter needs a name.".into());
        }
        // The heading, and an empty line to write on.
        let text = format!("= {}\n\n\n", quoin_source::escape_markup(&name));
        // A free name, even where the file there says the same.
        let stem = file_name(&name);
        let free = (1..1000)
            .map(|n| match n {
                1 => format!("{stem}.typ"),
                n => format!("{stem}-{n}.typ"),
            })
            .find(|f| !root.join(FOLDER).join(f).exists())
            .ok_or("There are too many chapters of that name already.")?;
        keep_in(&root, FOLDER, Path::new(&free), text.as_bytes())?.path
    } else {
        if !is_writing(chapter) || texts(open)(chapter).is_none() {
            return Err(format!("There is no chapter at {chapter}."));
        }
        // Typst stops at a file that is in itself.
        if made_of(chapter, &texts(open))
            .iter()
            .any(|(f, _)| f == path)
        {
            return Err("This file is in that chapter already, so it cannot go in here.".into());
        }
        chapter.to_string()
    };
    let edit = Edit::IncludeFile {
        at,
        path: named_from(path, &file),
        appendix,
    };
    open.compiler.refresh();
    let made = make_edit(open, path, Needs::Nothing, |doc| doc.edit(&edit));
    if made.is_err() && new {
        let _ = fs::remove_file(root.join(&file));
        open.compiler.refresh();
    }
    made
}

/// How numbered lists count where the file at `path` starts (#257): as the
/// template has them, or for a chapter as they do where the main file has it.
pub(crate) fn counting(open: &Open, path: &str) -> Counting {
    let main = &open.location.main;
    let Some(text) = open.compiler.source(main) else {
        return Counting::default();
    };
    // The files of its own that it reads for their functions.
    let mut modules: Vec<(String, String)> = Vec::new();
    let mut next = 0;
    let mut from = (main.clone(), text.clone());
    loop {
        for import in reads(&from.1).imports {
            let Some(file) = open.compiler.path_beside(&from.0, &import) else {
                continue;
            };
            if modules.len() < MOST_MODULES
                && !modules.iter().any(|(m, _)| *m == file)
                && let Some(source) = open.compiler.source(&file)
            {
                modules.push((file, source));
            }
        }
        let Some(module) = modules.get(next) else {
            break;
        };
        from = module.clone();
        next += 1;
    }
    let modules: Vec<String> = modules.into_iter().map(|(_, text)| text).collect();
    let start = counting_at_start(&text, &modules);
    if path == main {
        return start;
    }
    let config = Config {
        counting: start.clone(),
        ..Default::default()
    };
    let doc = Document::open(text, config);
    let here = doc.blocks().iter().position(|b| {
        let includes = reads(&doc.source()[b.range.clone()]).includes;
        includes
            .iter()
            .any(|i| open.compiler.path_beside(main, i).as_deref() == Some(path))
    });
    here.map_or(start, |i| doc.counting_at(i).from_outside())
}

/// The files a person writes in, by path, with what each is called.
#[tauri::command]
pub async fn chapters<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Vec<Chapter>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(all(&open))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::EditorDoc;

    fn folder(files: &[(&str, &str)]) -> (tempfile::TempDir, Open) {
        let dir = tempfile::tempdir().unwrap();
        for (file, text) in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let mut open = Open::for_test(dir.path());
        for (file, text) in files {
            let doc = EditorDoc::open(text, std::iter::empty());
            open.editors.insert(file.to_string(), doc);
        }
        (dir, open)
    }

    #[test]
    fn a_new_chapter_is_a_file_with_its_name_as_the_heading() {
        let (dir, mut open) = folder(&[("main.typ", "= Book\n\nOne.\n")]);
        let view = add(&mut open, "main.typ", 12, "  The #1\n tide ", true, false).unwrap();
        assert_eq!(
            view.source,
            "= Book\n\nOne.\n\n#include \"chapters/the-1-tide.typ\"\n\n\n"
        );
        let made = dir.path().join("chapters/the-1-tide.typ");
        assert_eq!(fs::read_to_string(&made).unwrap(), "= The \\#1 tide\n\n\n");
        assert!(open.compiler.compile(&Default::default()).pages.is_some());
        assert_eq!(
            all(&open),
            [
                Chapter {
                    file: "main.typ".into(),
                    title: Some("Book".into())
                },
                Chapter {
                    file: "chapters/the-1-tide.typ".into(),
                    title: Some("The #1 tide".into())
                },
            ]
        );
        assert!(add(&mut open, "main.typ", 0, " ", true, false).is_err());
        // Another of the same name is another file, and one that cannot go
        // in takes only its own away.
        add(&mut open, "main.typ", 0, "The #1 tide", true, false).unwrap();
        assert!(dir.path().join("chapters/the-1-tide-2.typ").exists());
        assert!(add(&mut open, "main.typ", 9999, "The #1 tide", true, false).is_err());
        let left = fs::read_dir(dir.path().join("chapters")).unwrap().count();
        assert_eq!(left, 2);
    }

    #[test]
    fn a_chapter_that_cannot_go_in_leaves_no_file() {
        let (dir, mut open) = folder(&[("main.typ", "#table([a])\n")]);
        assert!(add(&mut open, "main.typ", 9999, "Tide", true, false).is_err());
        assert!(!dir.path().join("chapters/tide.typ").exists());
        assert!(!dir.path().join("chapters/chapter-tide.typ").exists());
    }

    #[test]
    fn a_file_that_is_here_goes_in_by_the_way_to_it_and_never_in_itself() {
        let (_dir, mut open) = folder(&[
            ("main.typ", "#include \"chapters/one.typ\"\n"),
            ("chapters/one.typ", "One.\n"),
            ("chapters/two.typ", "Two.\n"),
        ]);
        let view = add(
            &mut open,
            "chapters/one.typ",
            4,
            "chapters/two.typ",
            false,
            false,
        )
        .unwrap();
        assert_eq!(view.source, "One.\n\n#include \"two.typ\"\n\n\n");
        for whole in ["main.typ", "chapters/one.typ"] {
            assert!(add(&mut open, "chapters/one.typ", 4, whole, false, false).is_err());
            // Letters would end with the chapter's own file.
            let made = add(&mut open, "chapters/one.typ", 4, "Annex", true, true);
            assert!(made.unwrap_err().contains("main file"));
        }
        for none in ["../other.typ", "chapters/three.typ", "refs.bib"] {
            assert!(add(&mut open, "main.typ", 0, none, false, false).is_err());
        }
    }

    #[test]
    fn names_are_safe_on_every_system() {
        for (name, file) in [
            ("Tides & winds", "tides-winds"),
            ("Con", "chapter-con"),
            ("../a", "chapter-a"),
            ("Écrire à Zoë", "écrire-à-zoë"),
            ("1", "1"),
            ("?", "chapter"),
        ] {
            assert_eq!(file_name(name), file);
        }
        for (from, file, named) in [
            ("main.typ", "chapters/a.typ", "chapters/a.typ"),
            ("chapters/a.typ", "chapters/b.typ", "b.typ"),
            ("parts/x/a.typ", "chapters/b.typ", "../../chapters/b.typ"),
        ] {
            assert_eq!(named_from(from, file), named);
        }
    }

    #[test]
    fn a_chapter_counts_as_it_does_where_it_goes_in() {
        let lib = "#let steps(body) = { set enum(numbering: \"I.\"); body }\n#let report(title: none, body) = {\n  set enum(numbering: \"a)\")\n  body\n}\n";
        let main = "#import \"template/lib.typ\": *\n#show: report.with(title: [T])\n\n#include \"chapters/one.typ\"\n\n#set enum(numbering: \"(i)\")\n\n#include \"chapters/two.typ\"\n\n#set enum(numbering: n => [#n])\n\n#include \"chapters/three.typ\"\n";
        let (_dir, mut open) = folder(&[
            ("main.typ", main),
            ("template/lib.typ", lib),
            ("chapters/one.typ", "+ one\n"),
            ("chapters/two.typ", "+ two\n\nMore.\n"),
            ("chapters/three.typ", "+ three\n\nMore.\n"),
        ]);
        let pattern = |p: &str| Counting::Pattern(p.into());
        assert_eq!(counting(&open, "main.typ"), pattern("a)"));
        assert_eq!(counting(&open, "chapters/one.typ"), pattern("a)"));
        assert_eq!(counting(&open, "chapters/two.typ"), pattern("(i)"));
        assert_eq!(counting(&open, "chapters/three.typ"), Counting::Unknown);

        let mut choose = |file: &str| {
            let counts = counting(&open, file);
            let doc = open.editors.get_mut(file).unwrap();
            doc.starts_counting(counts);
            let edit = serde_json::json!({"op": "setCounting", "block": 0, "sign": "A", "before": "", "after": ".", "at": 2});
            doc.edit(&serde_json::from_value(edit).unwrap())
        };
        let two = choose("chapters/two.typ").unwrap();
        assert_eq!(two.counting.as_deref(), Some("(i)"));
        assert_eq!(
            two.source,
            "#set enum(numbering: \"A.\")\n\n+ two\n\n#set enum(numbering: \"(i)\")\n\nMore.\n"
        );
        // What the main file has there cannot be set again in a chapter.
        assert!(
            choose("chapters/three.typ")
                .unwrap_err()
                .contains("Another file")
        );
    }

    #[test]
    fn only_files_to_write_in_are_chapters_in_the_order_they_print() {
        let (_dir, open) = folder(&[
            ("a-note.typ", "= A note\n"),
            ("chapters/one.typ", "= One\n"),
            (
                "chapters/two.typ",
                "#import \"../words.typ\": place\n\n= Two\n\n#let tide = [high]\n",
            ),
            ("look.typ", "#let look(body) = body\n"),
            (
                "main.typ",
                "#import \"look.typ\": look\n#import \"chapters/two.typ\": tide\n#show: look\n\n#include \"chapters/one.typ\"\n\n#include \"chapters/two.typ\"\n",
            ),
            ("quoin-data.typ", "#let data = 1\n"),
            ("template/lib.typ", "#let slot(body) = body\n"),
            ("words.typ", "#let place = [Whitby]\n"),
        ]);
        let files: Vec<String> = all(&open).into_iter().map(|c| c.file).collect();
        // Chapter two is imported from as well as printed.
        assert_eq!(
            files,
            [
                "main.typ",
                "chapters/one.typ",
                "chapters/two.typ",
                "a-note.typ"
            ]
        );
    }
}
