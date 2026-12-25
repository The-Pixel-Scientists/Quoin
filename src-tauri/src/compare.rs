// SPDX-License-Identifier: AGPL-3.0-or-later
//! Comparing two versions of the open document (issue #40): the pages of
//! the newer one with the changes marked, and a list of every change.
//!
//! Nothing here writes to the document. An older version is taken out into
//! a private temporary folder that goes when the comparison is closed.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use quoin_compile::{Compiled, Compiler, ExportFormat, Level, Location, PageOut, PagePoint};
use quoin_source::{Did, Part, Redline, What, redline};
use quoin_versions::{ChangeKind, Versions};
use serde::Serialize;
use tauri::{Manager, Runtime, WebviewWindow};
use tempfile::TempDir;

use crate::document::{Documents, inside, write_atomic};
use crate::versions::{kept, on_folder};

/// How often to try again without a change that Typst cannot draw.
const TRIES: usize = 12;

/// One change to the document's text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub file: String,
    pub did: Did,
    pub what: What,
    pub parts: Vec<Part>,
    /// Whether the pages show it.
    pub drawn: bool,
    /// Where on the pages it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<PagePoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// Nothing when the newer version cannot be drawn at all.
    pub pages: Option<Vec<PageOut>>,
    pub changes: Vec<Change>,
    /// Files that came, went, or are not Typst.
    pub files: Vec<quoin_versions::Change>,
}

/// What an open comparison holds, for its PDF.
struct Held {
    compiler: Compiler,
    /// Removed from the computer when this is dropped.
    _folder: Option<TempDir>,
}

/// Open comparisons, by window label.
#[derive(Default)]
pub struct Comparisons(Mutex<HashMap<String, Arc<Mutex<Held>>>>);

impl Comparisons {
    fn put(&self, label: &str, held: Held) {
        let mut all = self.0.lock().unwrap_or_else(|p| p.into_inner());
        all.insert(label.to_string(), Arc::new(Mutex::new(held)));
    }

    fn get(&self, label: &str) -> Result<Arc<Mutex<Held>>, String> {
        let all = self.0.lock().unwrap_or_else(|p| p.into_inner());
        all.get(label)
            .cloned()
            .ok_or_else(|| "The comparison is closed. Open it again.".into())
    }

    pub fn close(&self, label: &str) {
        let mut all = self.0.lock().unwrap_or_else(|p| p.into_inner());
        all.remove(label);
    }
}

/// One Typst file on both sides.
struct Pair {
    path: String,
    old: String,
    new: String,
    /// Its changes are listed one by one, not as one new file.
    listed: bool,
}

/// Draws the newer version with the changes in `pairs` marked. A change
/// that Typst cannot draw marked is drawn unmarked, and still listed.
fn draw(
    compiler: &mut Compiler,
    pairs: &[Pair],
    marked: bool,
) -> Result<(Option<Vec<PageOut>>, Vec<Change>), String> {
    let mut plain: Vec<HashSet<usize>> = vec![HashSet::new(); pairs.len()];
    let mut stage = if marked { 0 } else { 2 };
    let mut tries = 0;
    loop {
        let lines: Vec<Redline> = pairs
            .iter()
            .zip(&plain)
            .map(|(p, plain)| redline(&p.old, &p.new, plain))
            .collect();
        for (pair, line) in pairs.iter().zip(&lines) {
            let text = if stage == 2 { &pair.new } else { &line.source };
            compiler
                .set_source(&pair.path, text)
                .map_err(|e| e.to_string())?;
        }
        let out = compiler.compile(&HashSet::new());
        if out.pages.is_none() && stage < 2 {
            tries += 1;
            if tries > TRIES || !leave_out(&out, pairs, &lines, &mut plain) {
                // The mistake is somewhere else, such as in a function that
                // looks at what it is given: first leave out what is given
                // to functions, then everything.
                stage += 1;
                for (line, plain) in lines.iter().zip(&mut plain) {
                    plain.extend(line.changes.iter().enumerate().filter_map(|(i, c)| {
                        let prose =
                            matches!(c.what, What::Paragraph | What::Heading | What::ListItem);
                        (stage == 2 || !prose).then_some(i)
                    }));
                }
            }
            continue;
        }
        let mut changes = Vec::new();
        for (pair, line) in pairs.iter().zip(lines) {
            if !pair.listed {
                continue;
            }
            for c in line.changes {
                let drawn = c.drawn && stage < 2 && out.pages.is_some();
                let at = if drawn {
                    place(compiler, &pair.path, &line.source, c.range)
                } else {
                    None
                };
                changes.push(Change {
                    file: pair.path.clone(),
                    did: c.did,
                    what: c.what,
                    parts: c.parts,
                    drawn,
                    at,
                });
            }
        }
        return Ok((out.pages, changes));
    }
}

/// Notes the changes that the mistakes in `out` are in. False when there
/// is nothing new to note.
fn leave_out(
    out: &Compiled,
    pairs: &[Pair],
    lines: &[Redline],
    plain: &mut [HashSet<usize>],
) -> bool {
    let mut found = false;
    for d in out
        .diagnostics
        .iter()
        .filter(|d| d.severity == Level::Error)
    {
        let (Some(file), Some((start, end))) = (&d.file, d.range) else {
            continue;
        };
        for ((pair, line), plain) in pairs.iter().zip(lines).zip(&mut *plain) {
            if pair.path != *file {
                continue;
            }
            for (i, c) in line.changes.iter().enumerate() {
                if c.drawn && c.range.start < end.max(start + 1) && start < c.range.end {
                    found |= plain.insert(i);
                }
            }
        }
    }
    found
}

/// Where the first mark in `range` is drawn.
fn place(
    compiler: &Compiler,
    file: &str,
    source: &str,
    range: std::ops::Range<usize>,
) -> Option<PagePoint> {
    source[range.clone()]
        .char_indices()
        .filter(|(_, c)| c.is_alphanumeric())
        .map(|(i, _)| range.start + i)
        // The first words are the mark's own name; a few more is enough to
        // get past it and any markup.
        .step_by(4)
        .take(40)
        .find_map(|at| compiler.jump_from_cursor(file, at).first().copied())
}

fn is_typst(path: &str) -> bool {
    path.ends_with(".typ")
}

fn text(bytes: Option<Vec<u8>>) -> String {
    bytes
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// Compares version `from` with version `to`, or with the document as it
/// is now, with `unsaved` text in place of what is on disk.
fn compare(
    versions: &Versions,
    location: &Location,
    unsaved: &[(String, String)],
    from: &str,
    to: Option<&str>,
    marked: bool,
) -> Result<(Comparison, Held), String> {
    let mut differ = versions.difference(from, to).map_err(|e| e.to_string())?;
    let (folder, location) = match to {
        Some(id) => {
            let folder = tempfile::Builder::new()
                .prefix("quoin-version-")
                .tempdir()
                .map_err(|e| e.to_string())?;
            versions
                .take_out(id, folder.path())
                .map_err(|e| e.to_string())?;
            let location = Location {
                root: folder.path().to_path_buf(),
                main: location.main.clone(),
            };
            (Some(folder), location)
        }
        None => {
            for (path, _) in unsaved {
                if !differ.iter().any(|c| c.path == *path) {
                    differ.push(quoin_versions::Change {
                        path: path.clone(),
                        kind: ChangeKind::Changed,
                    });
                }
            }
            (None, location.clone())
        }
    };
    let mut compiler = Compiler::open(&location)
        .map_err(|_| format!("There is no {} in that version.", location.main))?;

    let mut pairs = Vec::new();
    // The main file first, then the others by name.
    differ.sort_by_key(|c| (c.path != location.main, c.path.clone()));
    for c in differ.iter().filter(|c| is_typst(&c.path)) {
        if c.kind == ChangeKind::Removed {
            continue;
        }
        let old = text(versions.file(from, &c.path).map_err(|e| e.to_string())?);
        let new = match unsaved.iter().find(|(p, _)| *p == c.path) {
            Some((_, now)) if to.is_none() => now.clone(),
            _ => text(quoin_compile::read_bytes(&location.root, &c.path).ok()),
        };
        pairs.push(Pair {
            path: c.path.clone(),
            listed: c.kind == ChangeKind::Changed,
            old,
            new,
        });
    }
    let (pages, changes) = draw(&mut compiler, &pairs, marked)?;
    let files = differ
        .into_iter()
        .filter(|c| !is_typst(&c.path) || c.kind != ChangeKind::Changed)
        .collect();
    Ok((
        Comparison {
            pages,
            changes,
            files,
        },
        Held {
            compiler,
            _folder: folder,
        },
    ))
}

/// Compares the file `kept` beside `file`, the other version of it that
/// "Keep both" leaves (#266), with `file` as it is now.
fn compare_beside(
    location: &Location,
    unsaved: &[(String, String)],
    kept: &str,
    file: &str,
    marked: bool,
) -> Result<(Comparison, Held), String> {
    let now = |path: &str| -> Result<String, String> {
        match unsaved.iter().find(|(p, _)| p == path) {
            Some((_, text)) => Ok(text.clone()),
            None => {
                std::fs::read_to_string(inside(&location.root, path)?).map_err(crate::words::words)
            }
        }
    };
    let pairs = [Pair {
        path: file.to_string(),
        old: now(kept)?,
        new: now(file)?,
        listed: true,
    }];
    let mut compiler = Compiler::open(location).map_err(|e| e.to_string())?;
    for (path, text) in unsaved {
        compiler.set_source(path, text).map_err(|e| e.to_string())?;
    }
    let (pages, changes) = draw(&mut compiler, &pairs, marked)?;
    Ok((
        Comparison {
            pages,
            changes,
            files: Vec::new(),
        },
        Held {
            compiler,
            _folder: None,
        },
    ))
}

/// Compares the other version `kept` of `file` with `file` as it is now.
#[tauri::command]
pub async fn compare_kept<R: Runtime>(
    window: WebviewWindow<R>,
    kept: String,
    file: String,
    marked: bool,
) -> Result<Comparison, String> {
    let (location, unsaved) = window.state::<Documents>().as_written(window.label())?;
    let (comparison, held) = on_folder(&window, move |_| {
        compare_beside(&location, &unsaved, &kept, &file, marked)
    })
    .await?;
    window.state::<Comparisons>().put(window.label(), held);
    Ok(comparison)
}

/// Compares version `from` with version `to`, or with the document as it
/// is now. With `marked` false the pages are drawn as they were.
#[tauri::command]
pub async fn compare_versions<R: Runtime>(
    window: WebviewWindow<R>,
    from: String,
    to: Option<String>,
    marked: bool,
) -> Result<Comparison, String> {
    let (location, unsaved) = window.state::<Documents>().as_written(window.label())?;
    let (comparison, held) = on_folder(&window, move |root| {
        compare(
            &kept(root)?,
            &location,
            &unsaved,
            &from,
            to.as_deref(),
            marked,
        )
    })
    .await?;
    window.state::<Comparisons>().put(window.label(), held);
    Ok(comparison)
}

/// Saves the pages of the open comparison as a PDF.
#[tauri::command]
pub async fn export_comparison<R: Runtime>(
    window: WebviewWindow<R>,
    path: PathBuf,
) -> Result<(), String> {
    let held = window.state::<Comparisons>().get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut held = held.lock().map_err(|e| e.to_string())?;
        let files = held
            .compiler
            .export(&ExportFormat::Pdf { standard: None })
            .map_err(|_| "These pages could not be made into a PDF.".to_string())?;
        write_atomic(&path, &files[0]).map_err(crate::words::words)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lets go of the open comparison and its temporary folder.
#[tauri::command]
pub fn close_comparison<R: Runtime>(window: WebviewWindow<R>) {
    window.state::<Comparisons>().close(window.label());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn document(files: &[(&str, &str)]) -> (TempDir, Versions, String, Location) {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), files);
        let versions = Versions::start(dir.path()).unwrap();
        let id = versions.save("First", "Ada").unwrap().unwrap().id;
        let location = Location::find(dir.path()).unwrap();
        (dir, versions, id, location)
    }

    fn write(dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            fs::write(dir.join(name), text).unwrap();
        }
    }

    #[test]
    fn a_version_is_compared_with_the_document_now() {
        let (dir, versions, first, location) = document(&[
            (
                "main.typ",
                "= Report\n\nWe planted ten trees.\n\n#include \"b.typ\"",
            ),
            ("b.typ", "Part two is here."),
            ("notes.txt", "a"),
        ]);
        write(
            dir.path(),
            &[("b.typ", "Part two was here."), ("notes.txt", "b")],
        );
        let unsaved = [(
            "main.typ".to_string(),
            "= Report\n\nWe planted twelve trees.\n\n#include \"b.typ\"".to_string(),
        )];
        let (out, held) = compare(&versions, &location, &unsaved, &first, None, true).unwrap();
        assert!(out.pages.is_some());
        let files: Vec<_> = out.changes.iter().map(|c| c.file.as_str()).collect();
        assert_eq!(files, ["main.typ", "b.typ"]);
        assert!(
            out.changes.iter().all(|c| c.drawn && c.at.is_some()),
            "{:?}",
            out.changes
        );
        assert_eq!(out.files.len(), 1);
        let words = held.compiler.page_text(0).unwrap();
        for word in ["ten", "twelve", "is", "was"] {
            assert!(words.contains(word), "{words}");
        }
        // Nothing in the folder has changed.
        assert_eq!(
            fs::read_to_string(dir.path().join("main.typ"))
                .unwrap()
                .matches("ten")
                .count(),
            1
        );
    }

    #[test]
    fn the_other_version_of_a_file_is_compared_with_it() {
        // Issue #266.
        let kept = "main (other version).typ";
        let (_dir, _, _, location) =
            document(&[("main.typ", "The old tide.\n"), (kept, "The high tide.\n")]);
        let unsaved = vec![("main.typ".to_string(), "The low tide.\n".to_string())];
        let (out, _) = compare_beside(&location, &unsaved, kept, "main.typ", true).unwrap();
        let said = |did| -> Vec<&str> {
            let parts = out.changes.iter().flat_map(|c| &c.parts);
            parts
                .filter(|p| p.did == did)
                .map(|p| p.text.trim())
                .collect()
        };
        assert_eq!(said(Did::Removed), ["high"]);
        assert_eq!(said(Did::Added), ["low"]);
        assert!(out.pages.is_some() && out.changes[0].at.is_some());
        assert!(compare_beside(&location, &[], "../x.typ", "main.typ", true).is_err());
    }

    #[test]
    fn two_old_versions_are_compared_in_a_folder_of_their_own() {
        let (dir, versions, first, location) = document(&[("main.typ", "One tree.")]);
        write(
            dir.path(),
            &[("main.typ", "Two trees."), ("extra.typ", "x")],
        );
        let second = versions.save("Second", "Ada").unwrap().unwrap().id;
        write(dir.path(), &[("main.typ", "#broken(")]);
        let (out, held) = compare(&versions, &location, &[], &first, Some(&second), true).unwrap();
        assert!(out.pages.is_some());
        assert_eq!(out.files[0].path, "extra.typ");
        let folder = held._folder.as_ref().unwrap().path().to_path_buf();
        assert!(folder.is_dir());
        drop(held);
        assert!(!folder.exists());

        // Without marks, the pages are the version's own.
        let (out, held) = compare(&versions, &location, &[], &first, Some(&second), false).unwrap();
        assert!(!out.changes[0].drawn);
        assert_eq!(held.compiler.page_text(0).unwrap().trim(), "Two trees.");

        // The document as it is now has a mistake in it: listed, not drawn.
        let (out, _) = compare(&versions, &location, &[], &first, None, true).unwrap();
        assert!(out.pages.is_none() && !out.changes.is_empty());
    }

    #[test]
    fn a_change_typst_cannot_draw_is_still_listed() {
        let main = |a: &str, b: &str| {
            format!("#let shout(it) = upper(it.text)\n\nA {a} line.\n\n#shout[{b}]\n\nEnd {a}.")
        };
        let (dir, versions, first, location) = document(&[("main.typ", &main("red", "stop"))]);
        write(dir.path(), &[("main.typ", &main("blue", "go"))]);
        let (out, held) = compare(&versions, &location, &[], &first, None, true).unwrap();
        assert!(out.pages.is_some());
        let drawn: Vec<_> = out.changes.iter().map(|c| c.drawn).collect();
        assert_eq!(drawn, [true, false, true]);
        assert!(held.compiler.page_text(0).unwrap().contains("GO"));
    }
}
