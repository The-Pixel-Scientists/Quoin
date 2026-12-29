// SPDX-License-Identifier: AGPL-3.0-or-later
//! Import (issue #26): turns a document written elsewhere into a new Quoin
//! document folder and opens it. The original file is only read.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE};
use quoin_import::{Imported, Remark};
use serde::Serialize;
use tauri::{AppHandle, Runtime, WebviewWindow};

use crate::dialogs::{self, Pick, Start};
use crate::document::{self, DocumentInfo, SETTINGS_FILE, write_atomic};
use crate::files;
use crate::parcel;
use crate::starters::{STARTER_SETTINGS, ensure_empty};
use crate::steady::held;

/// The new document, and what did not come across.
#[derive(Debug, Serialize)]
pub struct ImportedDocument {
    pub document: DocumentInfo,
    /// Sentences for the person, none when everything came.
    pub notes: Vec<String>,
}

/// Where the interface keeps comments (app/src/comments/comments.ts), and
/// how they are written there.
pub(crate) const COMMENTS_FILE: &str = ".quoin/comments.json";

#[derive(Serialize)]
struct Comments<'a> {
    format: u8,
    threads: Vec<Thread<'a>>,
}

#[derive(Serialize)]
struct Thread<'a> {
    id: String,
    #[serde(flatten)]
    words: Words<'a>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    resolved: bool,
    messages: Vec<Message<'a>>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Message<'a> {
    pub(crate) author: &'a str,
    pub(crate) at: &'a str,
    pub(crate) text: &'a str,
}

/// The words at `at` of a file, as the interface finds them again.
#[derive(Debug, Serialize)]
pub(crate) struct Words<'a> {
    file: String,
    quote: &'a str,
    prefix: String,
    suffix: String,
    /// In UTF-16, as the interface counts.
    near: usize,
}

impl<'a> Words<'a> {
    pub(crate) fn at(file: &str, text: &'a str, at: Option<&Range<usize>>) -> Self {
        /// Characters kept either side of the words.
        const CONTEXT: usize = 32;
        let (before, quote, after) = match at {
            Some(at) => (&text[..at.start], &text[at.clone()], &text[at.end..]),
            None => ("", "", ""),
        };
        let back = before.char_indices().rev().take(CONTEXT).last();
        Self {
            file: file.into(),
            quote,
            prefix: before[back.map_or(0, |(i, _)| i)..].into(),
            suffix: after.chars().take(CONTEXT).collect(),
            near: before.encode_utf16().count(),
        }
    }
}

pub(crate) fn messages(remark: &Remark) -> Vec<Message<'_>> {
    remark
        .messages
        .iter()
        .map(|m| Message {
            author: &m.author,
            at: &m.at,
            text: &m.text,
        })
        .collect()
}

/// The comments of an import as the interface reads them.
fn comments(imported: &Imported) -> Option<String> {
    if imported.comments.is_empty() {
        return None;
    }
    let threads = imported.comments.iter().enumerate().map(|(n, c)| Thread {
        id: format!("c-word-{}", n + 1),
        words: Words::at(MAIN_FILE, &imported.main, c.at.as_ref()),
        resolved: c.resolved,
        messages: messages(c),
    });
    let all = Comments {
        format: 1,
        threads: threads.collect(),
    };
    serde_json::to_string_pretty(&all).ok().map(|t| t + "\n")
}

/// Writes an import to `folder`, which may exist only if it is empty. When
/// a file cannot be written, a folder made here is taken away again.
pub fn write(folder: &Path, imported: &Imported) -> Result<Location, String> {
    ensure_empty(folder)?;
    let made = !folder.exists();
    let all = || -> Result<(), String> {
        fs::create_dir_all(folder).map_err(crate::words::words)?;
        for (path, bytes) in &imported.files {
            let path = document::inside(folder, path)?;
            write_atomic(&path, bytes).map_err(crate::words::words)?;
        }
        if let Some(text) = comments(imported) {
            let path = document::inside(folder, COMMENTS_FILE)?;
            write_atomic(&path, text.as_bytes()).map_err(crate::words::words)?;
        }
        write_atomic(&folder.join(SETTINGS_FILE), STARTER_SETTINGS.as_bytes())
            .map_err(crate::words::words)?;
        write_atomic(&folder.join(MAIN_FILE), imported.main.as_bytes()).map_err(crate::words::words)
    };
    if let Err(e) = all() {
        if made {
            let _ = fs::remove_dir_all(folder);
        }
        return Err(e);
    }
    Location::find(folder).map_err(|e| e.to_string())
}

/// Asks which file to import.
#[tauri::command]
pub async fn pick_import_file<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        "Import a document",
        |dialog| {
            let kinds = [quoin_import::EXTENSIONS, &[parcel::EXTENSION]].concat();
            dialog.add_filter("Documents Quoin can import", &kinds)
        },
    )
    .await
}

/// Says why the document at `source` cannot be imported, where that is plain
/// before it is read.
#[tauri::command]
pub async fn check_import(source: PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || quoin_import::check(&source))
        .await
        .map_err(|e| e.to_string())?
}

/// Asks which reviewed copy to bring back.
#[tauri::command]
pub async fn pick_reviewed_file<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        "Bring back a reviewed Word file",
        |dialog| dialog.add_filter("Word documents", &["docx", "docm"]),
    )
    .await
}

/// For a file that is something no one had thought of.
const NOT_READ: &str = "Quoin could not read that file, because of a fault in Quoin.";

/// Reads the document at `source` into a new folder at `path` and opens it.
#[tauri::command]
pub async fn import_document<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    path: PathBuf,
    source: PathBuf,
) -> Result<ImportedDocument, String> {
    let (location, notes) = tauri::async_runtime::spawn_blocking(move || {
        if parcel::is_parcel(&source) {
            let file = fs::File::open(&source).map_err(crate::words::words)?;
            return Ok((
                parcel::unpack(std::io::BufReader::new(file), &path)?,
                Vec::new(),
            ));
        }
        let imported = held(|| quoin_import::import(&source)).ok_or(NOT_READ)??;
        let location = write(&path, &imported)?;
        Ok::<_, String>((location, imported.notes))
    })
    .await
    .map_err(|e| e.to_string())??;
    let document = document::open_in(&app, &window, location).await?;
    Ok(ImportedDocument { document, notes })
}

/// Reads a document dropped on the window into a new folder and opens it.
/// The page has the file but not where it is, so the bytes come as the body
/// and stay in a folder of their own only while they are read. Anything the
/// document names beside it is not there, and the notes say so.
#[tauri::command]
pub async fn import_dropped<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    request: tauri::ipc::Request<'_>,
) -> Result<ImportedDocument, String> {
    let path = PathBuf::from(files::header(&request, "x-quoin-path")?);
    let name = files::header(&request, "x-quoin-name")?;
    let bytes = files::contents(&request)?;
    let (location, notes) = tauri::async_runtime::spawn_blocking(move || {
        if parcel::is_parcel(Path::new(&name)) {
            let file = std::io::Cursor::new(bytes);
            return Ok((parcel::unpack(file, &path)?, Vec::new()));
        }
        let imported = held(|| read_dropped(&name, &bytes)).ok_or(NOT_READ)??;
        let location = write(&path, &imported)?;
        Ok::<_, String>((location, imported.notes))
    })
    .await
    .map_err(|e| e.to_string())??;
    let document = document::open_in(&app, &window, location).await?;
    Ok(ImportedDocument { document, notes })
}

fn read_dropped(name: &str, bytes: &[u8]) -> Result<Imported, String> {
    let name = files::plain_name(name)?;
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = folder.path().join(name);
    fs::write(&file, bytes).map_err(crate::words::words)?;
    quoin_import::import(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_document_is_read_from_its_bytes() {
        let read = read_dropped("My notes.md", b"# Hello\n\n![A cat](cat.png)\n").unwrap();
        assert!(read.main.contains("Hello"), "{}", read.main);
        assert!(
            read.notes.iter().any(|n| n.contains("cat.png")),
            "{:?}",
            read.notes
        );
        assert!(read_dropped("../notes.md", b"x").is_err());
        assert!(read_dropped("notes.pages", b"x").is_err());
    }

    #[test]
    fn an_import_becomes_a_document_folder() {
        let name = format!("quoin-import-shell-{}", std::process::id());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        let imported = Imported {
            main: "= Hello\n".into(),
            files: vec![
                ("assets/a.svg".into(), b"<svg/>".to_vec()),
                (
                    quoin_source::STYLES_FILE.into(),
                    b"#let key-message(body) = text(weight: \"bold\", body)\n".to_vec(),
                ),
            ],
            comments: vec![quoin_import::Remark {
                at: Some(2..7),
                resolved: true,
                messages: vec![quoin_import::Said {
                    author: "Ada".into(),
                    at: "2026-12-24T10:00:00Z".into(),
                    text: "Hi?".into(),
                }],
            }],
            ..Default::default()
        };
        let folder = dir.join("report");
        let location = write(&folder, &imported).unwrap();
        assert_eq!(location.main, MAIN_FILE);
        assert!(folder.join("assets/a.svg").is_file());
        // As the interface writes them, for a file that changes little.
        assert_eq!(
            fs::read_to_string(folder.join(COMMENTS_FILE)).unwrap(),
            r#"{
  "format": 1,
  "threads": [
    {
      "id": "c-word-1",
      "file": "main.typ",
      "quote": "Hello",
      "prefix": "= ",
      "suffix": "\n",
      "near": 2,
      "resolved": true,
      "messages": [
        {
          "author": "Ada",
          "at": "2026-12-24T10:00:00Z",
          "text": "Hi?"
        }
      ]
    }
  ]
}
"#
        );
        // Its styles are on offer, and can be changed.
        assert!(folder.join(SETTINGS_FILE).is_file());
        let config = document::editor_config(&folder);
        let styles = crate::editor::EditorDoc::with(&imported.main, config)
            .view(None)
            .styles;
        assert!(styles.paragraph.is_empty());
        assert_eq!(styles.character[0].name, "key-message");
        assert!(styles.character[0].look.as_ref().unwrap().bold);
        assert!(write(&folder, &imported).is_err(), "not empty");

        // A path that leaves the folder stops the import and leaves nothing.
        let bad = Imported {
            files: vec![("../b.svg".into(), Vec::new())],
            ..imported
        };
        assert!(write(&dir.join("other"), &bad).is_err());
        assert!(!dir.join("other").exists() && !dir.join("b.svg").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
