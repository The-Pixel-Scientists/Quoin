// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bringing back a Word copy that someone reviewed (issue #278). Nothing is
//! changed here: the interface shows what came, and takes what the person
//! chose as an edit to each file.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use quoin_import::{Returned, returned};
use quoin_source::{Document, Proposal, come_home};
use serde_json::{Value, json};
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, Open};
use crate::import::{Words, messages};
use crate::search::writing;

/// A file larger than this is refused rather than read into memory.
const MOST_BYTES: u64 = 200 * 1024 * 1024;

fn read(path: &Path) -> Result<Returned, String> {
    let size = fs::metadata(path).map_err(crate::words::words)?.len();
    if size > MOST_BYTES {
        return Err("That file is over 200 MB, which is more than Quoin can read.".into());
    }
    returned(fs::read(path).map_err(crate::words::words)?)
}

/// The words at `at`, or none of the main file when the place is not known.
fn words<'a>(
    files: &'a [(String, &Document)],
    main: &str,
    file: Option<&str>,
    at: Option<&Range<usize>>,
) -> Words<'a> {
    let file = file.unwrap_or(main);
    let text = files.iter().find(|(f, _)| f == file);
    Words::at(file, text.map_or("", |(_, d)| d.source()), at)
}

/// What `theirs` changes in the open document, and the comments it has.
fn home(open: &mut Open, theirs: &Returned) -> Value {
    let names = writing(open);
    // What it would send to Word now, to tell what they changed without Word
    // keeping track. With an error in the document that cannot be told.
    let own = open.compiler.export_with_remarks(&[]).ok();
    let compared = own.is_some();
    let own = own.and_then(|file| returned(file).ok());
    let own = own.map_or_else(|| theirs.text.clone(), |own| own.text);
    let files: Vec<(String, &Document)> = names
        .into_iter()
        .filter_map(|f| {
            let doc = open.editors.get(&f)?.document();
            Some((f, doc))
        })
        .collect();
    let found = come_home(&files, &theirs.text, &own);
    let main = open.location.main.as_str();
    let change = |c: &Proposal| json!({ "change": c, "on": words(&files, main, c.file.as_deref(), c.near.as_ref()) });
    let changes: Vec<Value> = found.changes.iter().map(change).collect();
    let comments: Vec<Value> = theirs
        .remarks
        .iter()
        .zip(&found.comments)
        .map(|(remark, at)| {
            let (file, at) = at.as_ref().map(|(f, at)| (f.as_str(), at)).unzip();
            json!({
                "on": words(&files, main, file, at),
                "resolved": remark.resolved,
                "messages": messages(remark),
            })
        })
        .collect();
    json!({
        "changes": changes,
        "comments": comments,
        "had": found.had,
        "looks": theirs.looks,
        "lookedAt": found.looks,
        "compared": compared,
    })
}

/// Reads the Word file at `path` against the open document.
#[tauri::command(async)]
pub fn read_reviewed<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: PathBuf,
) -> Result<Value, String> {
    let theirs = read(&path)?;
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    Ok(home(&mut open, &theirs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Edit;

    #[test]
    fn a_copy_comes_back_to_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| fs::write(dir.path().join(file), text).unwrap();
        write(
            "main.typ",
            "= Harbours\n\nThe old quay.\n\n#include \"two.typ\"\n",
        );
        write("two.typ", "Mind the gap.\n");
        let mut open = Open::for_test(dir.path());
        let sent = open.compiler.export_with_remarks(&[]).unwrap();
        let nothing = home(&mut open, &returned(sent.clone()).unwrap());
        assert_eq!(nothing["changes"], json!([]));

        // Someone edits without keeping track, which is the same as the
        // document being changed since, though not saved.
        open.compiler
            .set_source("two.typ", "Mind the step.\n")
            .unwrap();
        let back = home(&mut open, &returned(sent).unwrap());
        let change = &back["changes"][0]["change"];
        assert_eq!(change["file"], "two.typ");
        assert_eq!(
            (&change["removed"], &change["added"]),
            (&json!("step"), &json!("gap"))
        );
        assert_eq!(back["changes"][0]["on"]["quote"], "step");

        // Taken as the interface sends it.
        let edit: Edit =
            serde_json::from_value(json!({ "op": "takeChanges", "takes": [change["take"]] }))
                .unwrap();
        let two = open.editors.get_mut("two.typ").unwrap();
        assert_eq!(two.edit(&edit).unwrap().source, "Mind the gap.\n");
        assert!(two.edit(&edit).unwrap_err().contains("changed"));
    }
}
