// SPDX-License-Identifier: AGPL-3.0-or-later
//! A copy of the open document for each row of a data file, in the shell:
//! which file its copies are for, which of them the pages show, and writing
//! them as PDFs.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use quoin_compile::Compiler;
use quoin_compile::copies::rows;
use quoin_source::{Config, DATA_FILE, DataItem, Document, EACH_FUNCTION};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, ExportError, Open, list_files, write_atomic};
use crate::words::words;

/// The most letters of a cell that go in a file's name.
const MOST_NAME: usize = 80;

/// The most bytes in a file's name on Linux. Other computers take as many
/// letters, of any script.
const MOST_BYTES: usize = 255;

/// The table a document has a copy for each row of.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Copies {
    /// Relative to the document's folder.
    pub file: String,
    /// Where the table is inside a JSON file.
    pub at: Vec<String>,
    pub columns: Vec<String>,
    /// How many rows there are, and so copies.
    pub count: usize,
    /// The row whose copy is on the pages, from 1.
    pub shown: usize,
    /// Why there can be no copies, when there cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The tables the document asks for its own row of.
fn asked_for(open: &Open) -> BTreeSet<(String, Vec<String>)> {
    let mut out = BTreeSet::new();
    for file in list_files(&open.location.root) {
        if !file.ends_with(".typ") || file == DATA_FILE {
            continue;
        }
        let Some(source) = open.compiler.source(&file) else {
            continue;
        };
        if !source.contains(EACH_FUNCTION) {
            continue;
        }
        for used in Document::open(source, Config::default()).data_uses() {
            if let Some(DataItem::Each { file, at, .. }) = used.item {
                out.insert((file, at));
            }
        }
    }
    out
}

/// What the open document has copies for, or nothing when it has only
/// itself.
fn copies_of(open: &Open) -> Option<Copies> {
    let tables = asked_for(open);
    let (file, at) = tables.first()?.clone();
    let mut out = Copies {
        file,
        at,
        shown: open.compiler.shown_row(),
        ..Copies::default()
    };
    if let Some((other, _)) = tables.iter().nth(1) {
        let (one, other) = (&out.file, other);
        out.problem = Some(match one == other {
            true => format!(
                "The document takes each copy’s words from two tables in {one}. Take them all from one."
            ),
            false => format!(
                "The document takes each copy’s words from both {one} and {other}. Take them all from one file."
            ),
        });
        return Some(out);
    }
    match rows(&open.location.root, &out.file, &out.at) {
        Ok((columns, rows)) if rows.is_empty() => {
            out.problem = Some(format!("{} has no rows yet.", out.file));
            out.columns = columns;
        }
        Ok((columns, rows)) => {
            out.columns = columns;
            out.count = rows.len();
        }
        Err(problem) => out.problem = Some(problem),
    }
    Some(out)
}

/// `cell` as part of a file's name on any computer, in up to `room` bytes.
fn name_from(cell: &str, room: usize) -> String {
    let plain: String = cell
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut left = room;
    let short: String = (words.chars().take(MOST_NAME))
        .take_while(|c| match left.checked_sub(c.len_utf8()) {
            Some(rest) => {
                left = rest;
                true
            }
            None => false,
        })
        .collect();
    short.trim_end_matches(['.', ' ']).to_string()
}

/// A name for each row, by what `cells` says in it. No two are the same, in
/// capitals or not, since that is one file on many computers. Each goes in
/// a file's name after `stem`.
fn names(cells: &[String], stem: &str) -> Vec<String> {
    // Besides the name: what joins them, a number for one that is there
    // already, the ending, and the one it has while it is written.
    let besides = stem.len() + " - ".len() + " (99999)".len() + ".pdf.quoin-tmp".len();
    let room = MOST_BYTES.saturating_sub(besides).max(16);
    let mut taken = HashSet::new();
    let mut out = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        let name = match name_from(cell, room) {
            name if name.is_empty() => format!("row {}", i + 1),
            name => name,
        };
        let mut own = name.clone();
        let mut n = 2;
        while !taken.insert(own.to_lowercase()) {
            own = format!("{name} ({n})");
            n += 1;
        }
        out.push(own);
    }
    out
}

/// What the open document has copies for, if it has.
#[tauri::command]
pub async fn copies<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Option<Copies>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(copies_of(&open))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Has the pages show the copy for row `row`, from 1, the next time they
/// are drawn.
#[tauri::command]
pub fn show_copy<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    row: usize,
) -> Result<(), String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    open.compiler.show_row(row.max(1));
    Ok(())
}

/// Writes a PDF for each row, in a new folder with the name in `path` and
/// each named by what `by` says in its row after that, or one PDF at `path`
/// with them all, or with `labels`, several on a sheet from that label of the
/// first one. The document can be written in while they are made.
/// Answers the files.
#[tauri::command]
pub async fn export_copies<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    made: tauri::State<'_, crate::files::Files>,
    path: PathBuf,
    by: Option<String>,
    labels: Option<usize>,
) -> Result<Vec<PathBuf>, ExportError> {
    let open = documents.get(window.label()).map_err(failed)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (compiler, root, copies) = {
            let open = open.lock().map_err(|e| failed(e.to_string()))?;
            let copies = copies_of(&open).ok_or_else(|| {
                failed("The document has nothing in it that changes with the row.".into())
            })?;
            let root = open.location.root.clone();
            (open.compiler.as_it_is(&root), root, copies)
        };
        if let Some(problem) = copies.problem {
            return Err(failed(problem));
        }
        let Some(by) = by else {
            let all = compiler.copies_pdf(copies.count, labels).map_err(wrong)?;
            write_atomic(&path, &all).map_err(|e| failed(words(e)))?;
            return Ok(vec![path]);
        };
        let (columns, rows) = rows(&root, &copies.file, &copies.at).map_err(failed)?;
        let at = (columns.iter().position(|c| *c == by))
            .ok_or_else(|| failed(format!("{} has no column “{by}” now.", copies.file)))?;
        let cells: Vec<String> = (rows.iter())
            .map(|r| r.get(at).cloned().unwrap_or_default())
            .collect();
        let stem = stem_of(&path);
        one_each(&compiler, &path, &names(&cells, &stem))
    })
    .await
    .map_err(|e| failed(e.to_string()))?
    .inspect(|paths| made.note_made(paths))
}

fn failed(message: String) -> ExportError {
    ExportError {
        message,
        diagnostics: vec![],
    }
}

fn wrong((row, diagnostics): (usize, Vec<quoin_compile::Diagnostic>)) -> ExportError {
    ExportError {
        message: format!("The copy for row {row} has an error."),
        diagnostics,
    }
}

/// The name in `path`, without its ending.
fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// A folder in the folder of `path` with its name, or the first of
/// "name (2)" and on that is not there.
fn free_folder(path: &Path, stem: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => path.with_file_name(stem),
            n => path.with_file_name(format!("{stem} ({n})")),
        })
        .find(|folder| folder.symlink_metadata().is_err())
        .unwrap_or_default()
}

/// Writes the copy for each row to a new folder, so none takes the place of
/// a file that is there. Until the last is written its name says that it is
/// not finished, and one that cannot be finished is taken away.
fn one_each(
    compiler: &Compiler,
    path: &Path,
    names: &[String],
) -> Result<Vec<PathBuf>, ExportError> {
    let stem = stem_of(path);
    let started = free_folder(path, &format!("{stem} (not finished)"));
    std::fs::create_dir(&started).map_err(|e| failed(words(e)))?;
    let files: Vec<String> = (names.iter())
        .map(|name| format!("{stem} - {name}.pdf"))
        .collect();
    let written = files.iter().enumerate().try_for_each(|(i, file)| {
        let pdf = compiler.copy_pdf(i + 1).map_err(|e| wrong((i + 1, e)))?;
        write_atomic(&started.join(file), &pdf).map_err(|e| failed(words(e)))
    });
    if let Err(why) = written {
        for file in &files {
            let _ = std::fs::remove_file(started.join(file));
        }
        let _ = std::fs::remove_dir(&started);
        return Err(why);
    }
    // Windows keeps a folder's name while something looks at a file in it.
    let mut tries = 0;
    let folder = loop {
        let folder = free_folder(path, &stem);
        match std::fs::rename(&started, &folder) {
            Ok(()) => break folder,
            Err(_) if tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            // They are all there, in a folder with the wrong name.
            Err(_) => break started,
        }
    };
    Ok(files.iter().map(|file| folder.join(file)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_copy_has_a_name_of_its_own_that_any_computer_takes() {
        let cells = [
            "Ann Jones",
            "ann jones",
            "A/B: \"C\"",
            " ",
            "Dr. Who...",
            "x\ny",
        ];
        let cells: Vec<String> = cells.iter().map(|c| c.to_string()).collect();
        assert_eq!(
            names(&cells, "Letter"),
            [
                "Ann Jones",
                "ann jones (2)",
                "A B C",
                "row 4",
                "Dr. Who",
                "x y"
            ]
        );
        assert_eq!(name_from(&"é".repeat(200), 200).chars().count(), MOST_NAME);
        // A letter of some scripts takes three bytes, and one name comes twice.
        let long = vec!["港".repeat(200), "港".repeat(200)];
        for name in names(&long, "Letter") {
            let file = format!("Letter - {name}.pdf.quoin-tmp");
            assert!(file.len() <= MOST_BYTES, "{}", file.len());
            assert!(name.starts_with("港港港"));
        }
    }

    #[test]
    fn the_copies_go_in_a_new_folder_or_leave_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let put = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
        put("main.typ", "#(\"Ann\", \"Bo\").at(int(sys.inputs.row) - 1)");
        let place = quoin_compile::Location::find(dir.path()).unwrap();
        let mut open = Compiler::open(&place).unwrap();
        let out = tempfile::tempdir().unwrap();
        let path = out.path().join("Letter.pdf");
        let names = ["Ann".to_string(), "Bo".to_string()];
        let there = || {
            let mut all: Vec<_> = std::fs::read_dir(out.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            all.sort();
            all
        };
        let compiler = open.as_it_is(dir.path());
        // What is written from now on is not in them.
        open.set_source("main.typ", "#sys.inputs.nothing").unwrap();
        let files = one_each(&compiler, &path, &names).unwrap();
        assert_eq!(files[1], out.path().join("Letter/Letter - Bo.pdf"));
        assert!(std::fs::read(&files[1]).unwrap().starts_with(b"%PDF"));
        one_each(&compiler, &path, &names[..1]).unwrap();
        assert_eq!(there(), ["Letter", "Letter (2)"]);

        // The third has nothing to say.
        let three = [names[0].clone(), names[1].clone(), "Cy".into()];
        let why = one_each(&compiler, &path, &three).unwrap_err();
        assert_eq!(why.message, "The copy for row 3 has an error.");
        assert!(!why.diagnostics.is_empty());
        assert_eq!(there(), ["Letter", "Letter (2)"]);
    }
}
