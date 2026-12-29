// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opening what Quoin has just made, in the program the computer has for it,
//! and the folder it is in. Nothing else: a document can name any path it
//! likes, and none of them gets here.

use std::path::{Path, PathBuf};

use tauri::State;

use crate::files::Files;

/// The kinds of file Quoin makes. A name with any other ending could be
/// taken for a program.
const KINDS: &[&str] = &[
    "docx", "epub", "html", "pdf", "png", "pptx", "quoin", "svg", "tex", "zip",
];

fn may_open(files: &Files, path: &Path) -> Result<(), String> {
    if !files.is_made(path) {
        return Err("Quoin opens only what it has made since it started.".into());
    }
    if !path.exists() {
        return Err("It is not there any more.".into());
    }
    let kind = path.extension().and_then(|e| e.to_str());
    let known = kind.is_some_and(|k| KINDS.contains(&k.to_ascii_lowercase().as_str()));
    if path.is_dir() || known {
        Ok(())
    } else {
        Err("Its name does not end as Quoin names such a file. Open it from its folder.".into())
    }
}

/// Opens a file that was made, or its folder.
#[tauri::command]
pub async fn open_made(files: State<'_, Files>, path: PathBuf) -> Result<(), String> {
    may_open(&files, &path)?;
    start_in_background(path).await
}

/// Where Microsoft has the font Aptos for apps that are not its own.
const APTOS: &str = "https://www.microsoft.com/download/details.aspx?id=106087";

/// Opens Microsoft's page for the font Aptos in the browser (#558).
#[tauri::command]
pub async fn open_aptos() -> Result<(), String> {
    start_in_background(APTOS.into()).await
}

/// Opens `path` in the program the computer has for it.
pub(crate) async fn start_in_background(path: PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || start(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "This computer has no program for it.".to_string())
}

#[cfg(windows)]
fn start(path: &Path) -> std::io::Result<()> {
    open::that_detached(path)
}

/// Starts the first program that manages it, of those that open things. One
/// that has nothing to open the file with stops at once and says so by its
/// answer; one that is still going after a moment has managed.
#[cfg(not(windows))]
fn start(path: &Path) -> std::io::Result<()> {
    first_that_opens(open::commands(path))
}

#[cfg(not(windows))]
fn first_that_opens(programs: Vec<std::process::Command>) -> std::io::Result<()> {
    let mut why = std::io::ErrorKind::NotFound.into();
    for mut program in programs {
        #[cfg(target_os = "linux")]
        without_ours(&mut program);
        match program.spawn() {
            Ok(mut started) => {
                let (tell, told) = std::sync::mpsc::channel();
                // Some of them stay until the file is closed.
                std::thread::spawn(move || tell.send(started.wait()));
                match told.recv_timeout(std::time::Duration::from_secs(3)) {
                    Ok(Ok(end)) if !end.success() => {
                        why = std::io::Error::other("it could not open the file");
                    }
                    _ => return Ok(()),
                }
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// An AppImage starts with places of its own to find libraries in, which
/// other programs must not be given.
#[cfg(target_os = "linux")]
fn without_ours(program: &mut std::process::Command) {
    if std::env::var_os("APPIMAGE").is_none() {
        return;
    }
    for name in [
        "GDK_PIXBUF_MODULE_FILE",
        "GIO_EXTRA_MODULES",
        "GSETTINGS_SCHEMA_DIR",
        "GTK_DATA_PREFIX",
        "GTK_EXE_PREFIX",
        "GTK_IM_MODULE_FILE",
        "GTK_PATH",
        "LD_LIBRARY_PATH",
    ] {
        program.env_remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_program_that_cannot_open_it_gives_way_to_the_next() {
        let sh = |what: &str| {
            let mut program = std::process::Command::new("sh");
            program.args(["-c", what]);
            program
        };
        assert!(first_that_opens(vec![]).is_err());
        assert!(first_that_opens(vec![sh("exit 3")]).is_err());
        assert!(first_that_opens(vec![sh("exit 3"), sh("exit 0")]).is_ok());
    }

    #[test]
    fn only_what_was_made_can_be_opened() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        for name in ["Report.PDF", "Report.exe", "other.pdf"] {
            std::fs::write(at(name), "x").unwrap();
        }
        let files = Files::default();
        assert!(may_open(&files, &at("Report.PDF")).is_err());
        assert!(may_open(&files, folder.path()).is_err());
        files.note_made(&[at("Report.PDF"), at("Report.exe"), at("gone.pdf")]);
        assert_eq!(may_open(&files, &at("Report.PDF")), Ok(()));
        assert_eq!(may_open(&files, folder.path()), Ok(()));
        for name in ["other.pdf", "Report.exe", "gone.pdf"] {
            assert!(may_open(&files, &at(name)).is_err(), "{name}");
        }
    }
}
