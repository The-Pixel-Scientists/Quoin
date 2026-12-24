// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding words in every file of a document (issue #204).
//!
//! Only the files a person writes in are searched: the `.typ` files of the
//! folder, less its template's and the ones Quoin puts there. In each, only
//! the words a reader sees, as Replace all changes them.

use std::fs;
use std::ops::Range;

use quoin_source::{DATA_FILE, FRAMES_FILE};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::chapters::{in_order, texts};
use crate::document::{Documents, Open, inside, list_files};
use crate::editor::EditorDoc;

/// The most matches listed. The counts go on past it.
const MOST_LISTED: usize = 1000;
/// How many characters of the words on each side are shown.
const AROUND: usize = 40;

/// One file's matches.
#[derive(Debug, Serialize, PartialEq)]
pub struct Found {
    pub file: String,
    pub count: usize,
    pub matches: Vec<Match>,
}

/// Where a match is, in bytes, with the words around it.
#[derive(Debug, Serialize, PartialEq)]
pub struct Match {
    pub from: usize,
    pub to: usize,
    pub before: String,
    pub words: String,
    pub after: String,
}

/// Whether a person writes in `file`.
pub(crate) fn is_writing(file: &str) -> bool {
    file.ends_with(".typ")
        && !file.starts_with("template/")
        && ![DATA_FILE, FRAMES_FILE].contains(&file)
}

/// The files a person writes in, in the order they print, each open as the
/// visual editor holds it and as it is on screen, saved or not.
pub(crate) fn writing(open: &mut Open) -> Vec<String> {
    let root = open.location.root.clone();
    let main = open.location.main.clone();
    let mut files: Vec<String> = list_files(&root)
        .into_iter()
        .filter(|f| is_writing(f))
        .collect();
    in_order(&mut files, &main, &texts(open));
    let unsaved = open.compiler.all_unsaved();
    let declarations = open.declarations();
    files.retain(|file| {
        let held = unsaved.iter().find(|(f, _)| f == file);
        let text = match held {
            Some((_, text)) => text.clone(),
            None => match inside(&root, file).map(fs::read_to_string) {
                Ok(Ok(text)) => text,
                _ => return false,
            },
        };
        // Read once, and kept as the visual editor keeps the files it shows.
        open.editors
            .entry(file.clone())
            .and_modify(|e| {
                if e.source() != text {
                    *e = EditorDoc::open(&text, declarations.iter().map(String::as_str));
                }
            })
            .or_insert_with(|| EditorDoc::open(&text, declarations.iter().map(String::as_str)));
        true
    });
    files
}

/// The matches in every file that has any, in the order they print.
pub(crate) fn find(open: &mut Open, query: &str, match_case: bool) -> Vec<Found> {
    if query.is_empty() {
        return Vec::new();
    }
    let files = writing(open);
    let mut left = MOST_LISTED;
    let mut out = Vec::new();
    for file in files {
        let Some(doc) = open.editors.get(&file).map(EditorDoc::document) else {
            continue;
        };
        let found = doc.find_text(query, match_case);
        if found.is_empty() {
            continue;
        }
        let listed = found.len().min(left);
        left -= listed;
        out.push(Found {
            file,
            count: found.len(),
            matches: (found[..listed].iter())
                .zip(doc.in_context(&found[..listed]))
                .map(|(at, words)| matched(at, words))
                .collect(),
        });
    }
    out
}

fn matched(at: &Range<usize>, (before, words, after): (String, String, String)) -> Match {
    let (before, after) = nearest(&before, &after);
    Match {
        from: at.start,
        to: at.end,
        before,
        words,
        after,
    }
}

/// The few words nearest to something, of all those `before` and `after` it.
pub(crate) fn nearest(before: &str, after: &str) -> (String, String) {
    let skip = before.chars().count().saturating_sub(AROUND);
    let start: String = before.chars().skip(skip).collect();
    let end: String = after.chars().take(AROUND).collect();
    (
        if skip > 0 {
            format!("…{start}")
        } else {
            start.trim_start().into()
        },
        if end.len() < after.len() {
            format!("{end}…")
        } else {
            end.trim_end().into()
        },
    )
}

/// Finds `query` in every file of the open document.
#[tauri::command(async)]
pub fn find_in_files<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    query: String,
    match_case: bool,
) -> Result<Vec<Found>, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    Ok(find(&mut open, &query, match_case))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Edit;

    #[test]
    fn finds_the_words_of_every_file_a_person_writes_in() {
        let dir = std::env::temp_dir().join(format!("quoin-search-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (a test's own folder)
        let _ = fs::remove_dir_all(&dir);
        for (file, text) in [
            (
                "main.typ",
                "= Harbours\n\n#include \"chapters/one.typ\"\n\nThe *old* harbour \\#1.\n",
            ),
            (
                "chapters/one.typ",
                "The harbour, and #strong(\"harbour\") and $harbour$.\n",
            ),
            ("chapters/two.typ", "Nothing here.\n"),
            ("template/kit.typ", "The harbour kit.\n"),
            (DATA_FILE, "harbour\n"),
            ("notes.md", "harbour\n"),
        ] {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let mut open = Open::for_test(&dir);
        let found = find(&mut open, "harbour", false);
        let counts: Vec<_> = found.iter().map(|f| (f.file.as_str(), f.count)).collect();
        assert_eq!(counts, [("main.typ", 2), ("chapters/one.typ", 1)]);
        let second = &found[0].matches[1];
        let first = &found[0].matches[0];
        assert_eq!((&*first.words, &*first.after), ("Harbour", "s"));
        assert_eq!(
            (&*second.before, &*second.words, &*second.after),
            ("The old ", "harbour", " #1.")
        );
        assert_eq!(find(&mut open, "harbour", true)[0].count, 1);
        assert!(find(&mut open, "", false).is_empty());

        // What is not saved yet is searched, not what is on disk.
        open.compiler
            .set_source("chapters/two.typ", "A harbour.\n")
            .unwrap();
        assert_eq!(find(&mut open, "harbour", false).len(), 3);
        // Looking takes no undo away.
        let change = Edit::ReplaceAll {
            query: "harbour".into(),
            text: "port".into(),
            match_case: false,
        };
        let one = "chapters/one.typ";
        let view = open.editors.get_mut(one).unwrap().edit(&change).unwrap();
        open.compiler.set_source(one, &view.source).unwrap();
        assert_eq!(find(&mut open, "port", false)[0].file, one);
        let back = open
            .editors
            .get_mut(one)
            .unwrap()
            .edit(&Edit::Undo)
            .unwrap();
        assert!(back.source.starts_with("The harbour"));
        let _ = fs::remove_dir_all(&dir);
    }
}
