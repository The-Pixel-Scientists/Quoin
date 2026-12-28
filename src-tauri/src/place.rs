// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the open document is on the computer: giving its folder another
//! name, and showing it (issue #465).

use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE};
use tauri::{AppHandle, Runtime, State, WebviewWindow};

use crate::document::{self, DocumentInfo, Documents, SETTINGS_FILE};

/// What Windows keeps for devices, whatever ending follows.
const DEVICES: &[&str] = &["CON", "PRN", "AUX", "NUL"];

/// What is wrong with `name` for a folder, on any computer: a document
/// goes from one to another.
fn trouble_with(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("Give it a name.".into());
    }
    let refused = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    if let Some(c) = name.chars().find(|c| refused(*c)) {
        return Some(match c.is_control() {
            true => "A name cannot have a line break or a tab in it.".into(),
            false => format!("A name cannot have {c} in it."),
        });
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Some("A name cannot begin or end with a full stop.".into());
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = |of: &str| {
        let number = stem.strip_prefix(of);
        number.is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    let device = DEVICES.contains(&stem.as_str()) || port("COM") || port("LPT");
    device.then(|| format!("Windows keeps the name {name} for itself."))
}

/// The folders that many things are in, whatever a document in one is called.
fn shared_folders() -> Vec<PathBuf> {
    let all = [
        dirs::home_dir(),
        dirs::document_dir(),
        dirs::desktop_dir(),
        dirs::download_dir(),
    ];
    all.into_iter().flatten().collect()
}

/// Where the folder of the document at `location` goes when it is called
/// `name`.
fn place_for(location: &Location, name: &str, shared: &[PathBuf]) -> Result<PathBuf, String> {
    if let Some(why) = trouble_with(name) {
        return Err(why);
    }
    let root = &location.root;
    let own = location.main == MAIN_FILE || root.join(SETTINGS_FILE).is_file();
    let (Some(above), Some(folder)) = (root.parent(), root.file_name()) else {
        return Err("This document is not in a folder that can have another name.".into());
    };
    if !own || shared.contains(root) {
        return Err(format!(
            "This document is the file {} in the folder {}, which may be for other things too. Close it here, then rename the file in its folder.",
            location.main,
            folder.to_string_lossy()
        ));
    }
    let to = above.join(name);
    // Where big and small letters are one, a change of only those finds itself.
    let itself = || fs::canonicalize(&to).ok() == fs::canonicalize(root).ok();
    if to.symlink_metadata().is_ok() && !itself() {
        return Err(format!(
            "There is something called {name} beside it already."
        ));
    }
    Ok(to)
}

/// Moves the folder at `from` to `to`, and says why when it cannot.
fn move_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|e| {
        format!(
            "{}. If another program has one of its files open, close it there first",
            crate::words::words(e)
        )
    })
}

/// Gives the open document's folder the name `name`, and goes on with it
/// there. What the visual editor can undo stays.
#[tauri::command]
pub async fn rename_document<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    documents: State<'_, Documents>,
    name: String,
) -> Result<DocumentInfo, String> {
    let label = window.label().to_string();
    let from = documents.root(&label)?;
    for (other, _) in documents.all() {
        if other != label && documents.place(&other).is_ok_and(|p| p == from) {
            return Err("It is open in another window too. Close it there first.".into());
        }
    }
    let open = documents.get(&label)?;
    let (was, to) = {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        let was = open.location.clone();
        let to = place_for(&was, name.trim(), &shared_folders())?;
        // Windows moves no folder that is being watched.
        open.watch = None;
        if let Err(why) = move_folder(&from, &to) {
            open.watch = document::watching(&app, &label, &from, &open.own);
            return Err(why);
        }
        (was, to)
    };
    let now = Location {
        root: to.clone(),
        main: was.main.clone(),
    };
    match document::open_in(&app, &window, now).await {
        Ok(info) => {
            crate::files::forget_recent(&app, &document::recent_path(&was));
            documents.carry_on(&label, &open)?;
            Ok(info)
        }
        Err(why) => {
            // Back where it was, for the document that is still open.
            move_folder(&to, &from)?;
            let mut open = open.lock().map_err(|e| e.to_string())?;
            open.watch = document::watching(&app, &label, &from, &open.own);
            Err(why)
        }
    }
}

/// Shows the open document's folder in the program the computer has for it.
#[tauri::command]
pub async fn show_folder<R: Runtime>(
    window: WebviewWindow<R>,
    documents: State<'_, Documents>,
) -> Result<(), String> {
    crate::made::start_in_background(documents.root(window.label())?).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_that_every_computer_takes() {
        for good in [
            "Report",
            "Annual report 2026",
            "Q1. Figures",
            "Ça va",
            "Connie",
            "COM12",
        ] {
            assert_eq!(trouble_with(good), None, "{good}");
        }
        for bad in [
            "", "a/b", r"a\b", "Why?", "a\nb", ".hidden", "end.", "con", "Aux.old", "com1",
        ] {
            assert!(trouble_with(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn only_a_folder_of_its_own_gets_the_name() {
        let above = tempfile::tempdir().unwrap();
        let folder = |name: &str, main: &str| {
            let root = above.path().join(name);
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join(main), "Words").unwrap();
            Location {
                root,
                main: main.into(),
            }
        };
        let report = folder("Report", MAIN_FILE);
        folder("Taken", MAIN_FILE);
        let to = |at: &Location, name: &str| place_for(at, name, &[above.path().join("Documents")]);
        assert_eq!(to(&report, "Final"), Ok(above.path().join("Final")));
        assert!(to(&report, "Taken").unwrap_err().contains("already"));
        // One file among others, and a folder that everything goes in.
        let letter = folder("Letters", "letter.typ");
        assert!(to(&letter, "Final").unwrap_err().contains("letter.typ"));
        assert!(to(&folder("Documents", MAIN_FILE), "Final").is_err());
        // With settings of its own it is a document, whatever it starts from.
        fs::write(letter.root.join(SETTINGS_FILE), "").unwrap();
        assert!(to(&letter, "Final").is_ok());

        move_folder(&report.root, &above.path().join("Final")).unwrap();
        assert!(above.path().join("Final").join(MAIN_FILE).is_file());
        assert!(move_folder(&report.root, &above.path().join("Again")).is_err());
    }
}
