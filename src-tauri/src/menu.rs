// SPDX-License-Identifier: AGPL-3.0-or-later
//! The native menu bar, file dialogs and extra windows.
//!
//! The shell owns the actions that need the system: the Open and New
//! dialogs, new and closed windows, and quitting. Every other menu item is
//! passed to the window in front as a `menu` event, and the interface does
//! the work. The interface keeps its own in-page shortcuts (Ctrl+K and the
//! like), so those menu items carry no accelerator here and a key press
//! never fires twice.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
#[cfg(target_os = "macos")]
use tauri::menu::PredefinedMenuItem;
use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_dialog::DialogExt;

use crate::files::Files;

/// Emitted to one window with a [`MenuAction`] when its menu item is chosen.
pub const MENU_EVENT: &str = "menu";
/// Emitted to one window with an [`OpenPath`] when the person picks a
/// document in a dialog or from Open Recent.
pub const OPEN_EVENT: &str = "file://open";
/// Emitted to one window with an [`OpenPath`] naming the folder for a new
/// document.
pub const NEW_EVENT: &str = "file://new";
/// Emitted to one window with an [`OpenPath`] naming the folder to save a
/// copy of the document in.
pub const SAVE_AS_EVENT: &str = "file://save-as";

/// The menu items the interface handles, as the `action` it receives.
pub const INTERFACE_ACTIONS: &[(&str, &str)] = &[
    ("undo", "Undo"),
    ("redo", "Redo"),
    ("select-all", "Select All"),
    ("new-from-template", "New from Template…"),
    ("import", "Import…"),
    ("open-published", "Open Published…"),
    ("find", "Find Anything"),
    ("shortcuts", "Keyboard Shortcuts"),
    ("save", "Save"),
    ("save-version", "Save Version…"),
    ("versions", "Versions"),
    ("export-pdf", "Export…"),
    ("preferences", "Preferences…"),
    ("toggle-preview", "Page Preview"),
    ("focus", "Focus View"),
    ("zoom-in", "Zoom In"),
    ("zoom-out", "Zoom Out"),
    ("zoom-reset", "Fit Page Width"),
];

const OPEN: &str = "open";
const OPEN_FOLDER: &str = "open-folder";
const NEW_DOCUMENT: &str = "new-document";
const NEW_WINDOW: &str = "new-window";
const SAVE_AS: &str = "save-as";
const CLEAR_RECENT: &str = "clear-recent";
#[cfg_attr(target_os = "macos", allow(dead_code))]
const CLOSE_WINDOW: &str = "close-window";
#[cfg_attr(target_os = "macos", allow(dead_code))]
const QUIT: &str = "quit";
const RECENT_PREFIX: &str = "recent:";

#[derive(Clone, Debug, Serialize)]
pub struct MenuAction {
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpenPath {
    pub path: PathBuf,
}

/// File types the Open dialog offers, as (name, extensions).
pub const OPEN_FILTERS: &[(&str, &[&str])] = &[("Typst documents", &["typ"])];

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let item =
        |id: &str, label: &str, accel: Option<&str>| MenuItem::with_id(app, id, label, true, accel);
    let action = |id: &str| {
        let (_, label) = INTERFACE_ACTIONS
            .iter()
            .find(|(a, _)| *a == id)
            .expect("known action");
        item(id, label, None)
    };

    let about = AboutMetadata {
        name: Some("Quoin".into()),
        version: Some(app.package_info().version.to_string()),
        copyright: Some("Copyright 2026 the Quoin contributors".into()),
        license: Some("AGPL-3.0-or-later".into()),
        website: Some("https://github.com/The-Pixel-Scientists/Quoin".into()),
        website_label: Some("Quoin on GitHub".into()),
        ..Default::default()
    };

    let recent_paths = app
        .try_state::<Files>()
        .map(|f| f.recent())
        .unwrap_or_default();
    let mut recent = SubmenuBuilder::new(app, "Open Recent");
    for (i, path) in recent_paths.iter().enumerate() {
        let label = path.display().to_string();
        recent = recent.item(&item(&format!("{RECENT_PREFIX}{i}"), &label, None)?);
    }
    if recent_paths.is_empty() {
        recent = recent.item(&MenuItem::with_id(
            app,
            "recent-none",
            "No Recent Documents",
            false,
            None::<&str>,
        )?);
    }
    let recent = recent
        .separator()
        .item(&MenuItem::with_id(
            app,
            CLEAR_RECENT,
            "Clear Recent",
            !recent_paths.is_empty(),
            None::<&str>,
        )?)
        .build()?;

    let file = SubmenuBuilder::new(app, "File")
        .item(&item(NEW_DOCUMENT, "New Document…", Some("CmdOrCtrl+N"))?)
        .item(&item("new-from-template", "New from Template…", None)?)
        .item(&item(NEW_WINDOW, "New Window", Some("CmdOrCtrl+Shift+N"))?)
        .separator()
        .item(&item(OPEN, "Open…", Some("CmdOrCtrl+O"))?)
        .item(&item(
            OPEN_FOLDER,
            "Open Folder…",
            Some("CmdOrCtrl+Shift+O"),
        )?)
        .item(&item("open-published", "Open Published…", None)?)
        .item(&recent)
        .item(&item("import", "Import…", None)?)
        .separator()
        .item(&item("save", "Save", Some("CmdOrCtrl+S"))?)
        .item(&item(SAVE_AS, "Save As…", Some("CmdOrCtrl+Shift+S"))?)
        .separator()
        .item(&action("save-version")?)
        .item(&action("versions")?)
        .separator()
        .item(&item("export-pdf", "Export…", Some("CmdOrCtrl+E"))?)
        .separator();
    // The system's own Close Window and Quit items are drawn disabled on
    // Linux, so outside macOS they are Quoin's own. Both still ask first
    // about unsaved writing (see guard.rs).
    #[cfg(target_os = "macos")]
    let file = file.item(&PredefinedMenuItem::close_window(
        app,
        Some("Close Window"),
    )?);
    #[cfg(not(target_os = "macos"))]
    let file = file
        .item(&item(CLOSE_WINDOW, "Close Window", Some("CmdOrCtrl+W"))?)
        .separator()
        .item(&item(QUIT, "Quit Quoin", Some("CmdOrCtrl+Q"))?);

    // Undo and Redo are Quoin's own items, not the system's: the visual
    // editor keeps its undo in the shell, and on Windows the system items
    // took Ctrl+Z before the page saw it, so it did nothing.
    #[cfg(target_os = "macos")]
    const REDO_KEY: &str = "CmdOrCtrl+Shift+Z";
    #[cfg(not(target_os = "macos"))]
    const REDO_KEY: &str = "CmdOrCtrl+Y";
    let edit = SubmenuBuilder::new(app, "Edit")
        .item(&item("undo", "Undo", Some("CmdOrCtrl+Z"))?)
        .item(&item("redo", "Redo", Some(REDO_KEY))?)
        .separator()
        .cut()
        .copy()
        .paste()
        .item(&item("select-all", "Select All", Some("CmdOrCtrl+A"))?);
    // Preferences sit in the app menu on macOS, at the foot of Edit elsewhere.
    #[cfg(not(target_os = "macos"))]
    let edit = edit
        .separator()
        .item(&item("preferences", "Preferences…", Some("CmdOrCtrl+,"))?);
    let edit = edit.build()?;

    let view = SubmenuBuilder::new(app, "View")
        .item(&action("toggle-preview")?)
        .item(&action("focus")?)
        .separator()
        .item(&action("zoom-in")?)
        .item(&action("zoom-out")?)
        .item(&action("zoom-reset")?)
        .separator()
        .item(&action("find")?)
        .build()?;

    let help = SubmenuBuilder::new(app, "Help").item(&item(
        "shortcuts",
        "Keyboard Shortcuts",
        Some("CmdOrCtrl+/"),
    )?);
    #[cfg(not(target_os = "macos"))]
    let help = help.separator().about(Some(about.clone()));

    let mut menu = MenuBuilder::new(app);
    #[cfg(target_os = "macos")]
    {
        let app_menu = SubmenuBuilder::new(app, "Quoin")
            .about(Some(about))
            .separator()
            .item(&item("preferences", "Preferences…", Some("CmdOrCtrl+,"))?)
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        menu = menu.item(&app_menu);
    }
    menu = menu
        .item(&file.build()?)
        .item(&edit)
        .item(&view)
        .item(&help.build()?);
    menu.build()
}

/// Handles a chosen menu item.
pub fn on_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let front = front_window(app);
    let target = front.as_ref().map(|w| w.label().to_string());
    let send = move |handle: &AppHandle<R>, event: &'static str, path: Option<PathBuf>| {
        if let (Some(path), Some(label)) = (path, target.clone()) {
            let _ = handle.emit_to(label.as_str(), event, OpenPath { path });
        }
    };
    let handle = app.clone();
    match id {
        NEW_WINDOW => {
            if let Err(e) = new_window(app) {
                eprintln!("quoin: could not open a window: {e}");
            }
        }
        OPEN => pick_document(app, move |p| send(&handle, OPEN_EVENT, p)),
        OPEN_FOLDER => pick_folder(app, "Open document folder", move |p| {
            send(&handle, OPEN_EVENT, p)
        }),
        NEW_DOCUMENT => pick_new_folder(app, "New document", "Untitled", move |p| {
            send(&handle, NEW_EVENT, p)
        }),
        SAVE_AS => pick_new_folder(app, "Save a copy of the document", "Copy", move |p| {
            send(&handle, SAVE_AS_EVENT, p)
        }),
        CLEAR_RECENT => crate::files::clear_recent(app),
        // Closing goes through CloseRequested, so unsaved writing is asked
        // about first.
        CLOSE_WINDOW => {
            if let Some(window) = front {
                let _ = window.close();
            }
        }
        QUIT => {
            if !crate::guard::hold_exit(app) {
                app.exit(0);
            }
        }
        other if other.starts_with(RECENT_PREFIX) => {
            let index: Option<usize> = other[RECENT_PREFIX.len()..].parse().ok();
            let recent = app.state::<Files>().recent();
            send(app, OPEN_EVENT, index.and_then(|i| recent.get(i)).cloned());
        }
        other if INTERFACE_ACTIONS.iter().any(|(a, _)| *a == other) => {
            if let Some(window) = front {
                let _ = window.emit_to(
                    window.label(),
                    MENU_EVENT,
                    MenuAction {
                        action: other.to_string(),
                    },
                );
            }
        }
        _ => {}
    }
}

/// Rebuilds the menu bar, after the recent documents change.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) {
    match build(app) {
        Ok(menu) => {
            let _ = app.set_menu(menu);
        }
        Err(e) => eprintln!("quoin: could not rebuild the menu: {e}"),
    }
}

/// The focused window, or failing that the newest one.
pub fn front_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    let windows = app.webview_windows();
    windows
        .values()
        .find(|w| w.is_focused().unwrap_or(false))
        .or_else(|| windows.values().max_by_key(|w| w.label().to_string()))
        .cloned()
}

static NEXT_WINDOW: AtomicU32 = AtomicU32::new(2);

/// Opens another Quoin window, for another document.
pub fn new_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<WebviewWindow<R>> {
    let label = format!("main-{}", NEXT_WINDOW.fetch_add(1, Ordering::Relaxed));
    WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .title("Quoin")
        .inner_size(1360.0, 860.0)
        .min_inner_size(960.0, 600.0)
        // The page takes drops itself (issue #31); Windows allows only one
        // of the two. The first window says the same in tauri.conf.json.
        .disable_drag_drop_handler()
        .build()
}

/// Shows the Open dialog for a Typst file.
pub fn pick_document<R: Runtime>(
    app: &AppHandle<R>,
    done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let mut dialog = app.dialog().file().set_title("Open document");
    for (name, extensions) in OPEN_FILTERS {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.pick_file(move |file| done(file.and_then(|f| f.into_path().ok())));
}

/// Shows the system's folder picker.
pub fn pick_folder<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    app.dialog()
        .file()
        .set_title(title)
        .pick_folder(move |folder| done(folder.and_then(|f| f.into_path().ok())));
}

/// Asks for the name and place of a new document folder, with the save
/// dialog, which lets the person type a name that does not exist yet.
pub fn pick_new_folder<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    name: &str,
    done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    app.dialog()
        .file()
        .set_title(title)
        .set_file_name(name)
        .save_file(move |file| done(file.and_then(|f| f.into_path().ok())));
}

async fn wait<T: Send + 'static>(
    start: impl FnOnce(Box<dyn FnOnce(Option<T>) + Send>),
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    start(Box::new(move |v| {
        let _ = tx.send(v);
    }));
    tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .ok()
        .flatten()
}

/// The interface's Open button: a `.typ` file, or nothing if cancelled.
#[tauri::command]
pub async fn pick_document_command<R: Runtime>(app: AppHandle<R>) -> Option<PathBuf> {
    wait(|done| pick_document(&app, done)).await
}

/// The interface's Open Folder button.
#[tauri::command]
pub async fn pick_folder_command<R: Runtime>(app: AppHandle<R>) -> Option<PathBuf> {
    wait(|done| pick_folder(&app, "Open document folder", done)).await
}

/// The interface's New Document button: where to make the folder.
#[tauri::command]
pub async fn pick_new_folder_command<R: Runtime>(
    app: AppHandle<R>,
    title: Option<String>,
    name: Option<String>,
) -> Option<PathBuf> {
    let title = title.unwrap_or_else(|| "New document".into());
    let name = name.unwrap_or_else(|| "Untitled".into());
    wait(|done| pick_new_folder(&app, &title, &name, done)).await
}

/// Opens another window, for the interface's own New Window control.
#[tauri::command]
pub fn new_window_command<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    new_window(&app).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_actions_have_unique_ids_apart_from_the_shells() {
        let mut ids: Vec<_> = INTERFACE_ACTIONS.iter().map(|(a, _)| *a).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), INTERFACE_ACTIONS.len());
        for own in [
            OPEN,
            OPEN_FOLDER,
            NEW_DOCUMENT,
            NEW_WINDOW,
            SAVE_AS,
            CLEAR_RECENT,
        ] {
            assert!(!ids.contains(&own), "{own} is the shell's");
        }
    }
}
