// SPDX-License-Identifier: AGPL-3.0-or-later
//! The native menu bar, file dialogs and extra windows.
//!
//! The shell owns the actions that need the system: the Open and New
//! dialogs, new and closed windows, and quitting. Every other menu item is
//! passed to the window in front as a `menu` event, and the interface does
//! the work. The interface keeps its own in-page shortcuts (Ctrl+K and the
//! like), so those menu items carry no accelerator here and a key press
//! never fires twice. On Windows the page hears the menu's keys too, and
//! hands them back through [`menu_key`].

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
#[cfg(target_os = "macos")]
use tauri::menu::PredefinedMenuItem;
use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::dialogs::{self, Pick, Start};
use crate::files::Files;
use crate::here::{self, HERE_PREFIX};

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
    ("change-template", "Change Template…"),
    ("import", "Import…"),
    ("reviewed", "Bring Back a Reviewed Word File…"),
    ("send", "Send a Copy as One File…"),
    ("open-published", "Open Published…"),
    ("rename", "Rename…"),
    ("show-folder", "Open the Document’s Folder"),
    ("find", "Find Anything"),
    ("guide", "Quoin Guide"),
    ("shortcuts", "Keyboard Shortcuts"),
    ("licences", "Licences"),
    ("updates", "Check for Updates…"),
    ("save", "Save"),
    ("save-version", "Save Version…"),
    ("versions", "Versions"),
    ("export-pdf", "Export…"),
    ("print", "Print…"),
    ("preferences", "Preferences…"),
    ("toggle-preview", "Pages"),
    ("comments", "Comments"),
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

/// The keys the menus own, by menu item. Undo, Redo and Select All have
/// keys too, but those also work in the page. `shortcuts.ts` lists the
/// same keys, and a test there reads this list.
pub const MENU_KEYS: &[(&str, &str)] = &[
    (NEW_DOCUMENT, "CmdOrCtrl+N"),
    (NEW_WINDOW, "CmdOrCtrl+Shift+N"),
    (OPEN, "CmdOrCtrl+O"),
    (OPEN_FOLDER, "CmdOrCtrl+Shift+O"),
    ("save", "CmdOrCtrl+S"),
    (SAVE_AS, "CmdOrCtrl+Shift+S"),
    ("export-pdf", "CmdOrCtrl+E"),
    ("print", "CmdOrCtrl+P"),
    ("preferences", "CmdOrCtrl+,"),
    ("guide", "F1"),
    ("shortcuts", "CmdOrCtrl+/"),
    (CLOSE_WINDOW, "CmdOrCtrl+W"),
    (QUIT, "CmdOrCtrl+Q"),
];

#[derive(Clone, Debug, Serialize)]
pub struct MenuAction {
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpenPath {
    pub path: PathBuf,
}

/// The documents that Quoin opens as they are.
const OWN: &[&str] = &["typ", "quoin"];

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let item =
        |id: &str, label: &str, accel: Option<&str>| MenuItem::with_id(app, id, label, true, accel);
    let keyed = |id: &str, label: &str| {
        let keys = MENU_KEYS.iter().find(|(i, _)| *i == id).map(|(_, k)| *k);
        item(id, label, keys)
    };
    let action = |id: &str| {
        let (_, label) = INTERFACE_ACTIONS
            .iter()
            .find(|(a, _)| *a == id)
            .expect("known action");
        item(id, label, None)
    };

    let about = AboutMetadata {
        name: Some("Fairfold Quoin".into()),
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
        .item(&keyed(NEW_DOCUMENT, "New Document…")?)
        .item(&item("new-from-template", "New from Template…", None)?)
        .item(&keyed(NEW_WINDOW, "New Window")?)
        .separator()
        .item(&keyed(OPEN, "Open…")?)
        .item(&keyed(OPEN_FOLDER, "Open Folder…")?)
        .item(&item("open-published", "Open Published…", None)?)
        .item(&recent)
        .item(&item("import", "Import…", None)?)
        .separator()
        .item(&keyed("save", "Save")?)
        .item(&keyed(SAVE_AS, "Save As…")?)
        .item(&action("rename")?)
        .item(&action("show-folder")?)
        .separator()
        .item(&action("save-version")?)
        .item(&action("versions")?)
        .item(&action("change-template")?)
        .separator()
        .item(&keyed("export-pdf", "Export…")?)
        .item(&item("send", "Send a Copy as One File…", None)?)
        .item(&item("reviewed", "Bring Back a Reviewed Word File…", None)?)
        .item(&keyed("print", "Print…")?)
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
        .item(&keyed(CLOSE_WINDOW, "Close Window")?)
        .separator()
        .item(&keyed(QUIT, "Quit Quoin")?);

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
        .item(&keyed("preferences", "Preferences…")?);
    let edit = edit.build()?;

    let view = SubmenuBuilder::new(app, "View")
        .item(&action("toggle-preview")?)
        .item(&action("comments")?)
        .item(&action("focus")?)
        .separator()
        .item(&action("zoom-in")?)
        .item(&action("zoom-out")?)
        .item(&action("zoom-reset")?)
        .separator()
        .item(&action("find")?)
        .build()?;

    let help = SubmenuBuilder::new(app, "Help")
        .item(&keyed("guide", "Quoin Guide")?)
        .item(&keyed("shortcuts", "Keyboard Shortcuts")?)
        .item(&action("licences")?)
        .separator()
        .item(&action("updates")?);
    #[cfg(not(target_os = "macos"))]
    let help = help.about(Some(about.clone()));

    let mut menu = MenuBuilder::new(app);
    #[cfg(target_os = "macos")]
    {
        let app_menu = SubmenuBuilder::new(app, "Fairfold Quoin")
            .about(Some(about))
            .separator()
            .item(&keyed("preferences", "Preferences…")?)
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
    choose(app, id, front_window(app));
}

/// Sends the path a dialog answers to the window it was asked over.
fn send_answer<R: Runtime, F>(
    window: Option<WebviewWindow<R>>,
    event: &'static str,
    ask: impl FnOnce(WebviewWindow<R>) -> F + Send + 'static,
) where
    F: Future<Output = Option<PathBuf>> + Send,
{
    let Some(window) = window else { return };
    tauri::async_runtime::spawn(async move {
        if let Some(path) = ask(window.clone()).await {
            let _ = window.emit_to(window.label(), event, OpenPath { path });
        }
    });
}

/// Does what the menu item `id` does, for the window in front.
fn choose<R: Runtime>(app: &AppHandle<R>, id: &str, front: Option<WebviewWindow<R>>) {
    match id {
        NEW_WINDOW => {
            // On Windows a window made on the thread that handles events
            // waits for itself for ever.
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = new_window(&app) {
                    eprintln!("quoin: could not open a window: {e}");
                }
            });
        }
        OPEN => send_answer(
            front,
            OPEN_EVENT,
            |w| async move { pick_document(&w).await },
        ),
        OPEN_FOLDER => send_answer(front, OPEN_EVENT, |w| async move { pick_folder(&w).await }),
        NEW_DOCUMENT => send_answer(front, NEW_EVENT, |w| async move {
            pick_new_folder(&w, "New document", "Untitled").await
        }),
        SAVE_AS => send_answer(front, SAVE_AS_EVENT, |w| async move {
            pick_new_folder(&w, "Save a copy of the document", "Copy").await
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
        other if other.starts_with(HERE_PREFIX) => here::choose(app, other),
        other if other.starts_with(RECENT_PREFIX) => {
            let index: Option<usize> = other[RECENT_PREFIX.len()..].parse().ok();
            let recent = app.state::<Files>().recent();
            let path = index.and_then(|i| recent.get(i)).cloned();
            send_answer(front, OPEN_EVENT, |_| async move { path });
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
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .title("Fairfold Quoin")
        .inner_size(1360.0, 860.0)
        .min_inner_size(960.0, 600.0);
    // The page takes drops itself (issue #31); Windows allows only one of
    // the two. The first window says the same in tauri.conf.json. On Linux
    // the shell takes them (drops.rs).
    #[cfg(not(target_os = "linux"))]
    let window = window.disable_drag_drop_handler();
    window.build()
}

/// Asks for a Typst file to open.
pub async fn pick_document<R: Runtime>(window: &WebviewWindow<R>) -> Option<PathBuf> {
    dialogs::ask(
        window,
        Pick::File,
        Start::BesideLast,
        "Open document",
        |dialog| {
            // The interface asks to import those from elsewhere (issue #554).
            let all = [OWN, quoin_import::EXTENSIONS].concat();
            dialog
                .add_filter("Documents", &all)
                .add_filter("Quoin and Typst documents", OWN)
        },
    )
    .await
}

/// Asks for a document folder to open.
pub async fn pick_folder<R: Runtime>(window: &WebviewWindow<R>) -> Option<PathBuf> {
    let title = "Open document folder";
    dialogs::ask(window, Pick::Folder, Start::BesideLast, title, |d| d).await
}

/// Asks for the name and place of a new document folder, with the save
/// dialog, which lets the person type a name that does not exist yet.
pub async fn pick_new_folder<R: Runtime>(
    window: &WebviewWindow<R>,
    title: &str,
    name: &str,
) -> Option<PathBuf> {
    dialogs::ask(window, Pick::Save, Start::BesideLast, title, |dialog| {
        dialog.set_file_name(name)
    })
    .await
}

/// The interface's Open button: a `.typ` file, or nothing if cancelled.
#[tauri::command]
pub async fn pick_document_command<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    pick_document(&window).await
}

/// The interface's Open Folder button.
#[tauri::command]
pub async fn pick_folder_command<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    pick_folder(&window).await
}

/// The interface's New Document button: where to make the folder.
#[tauri::command]
pub async fn pick_new_folder_command<R: Runtime>(
    window: WebviewWindow<R>,
    title: Option<String>,
    name: Option<String>,
) -> Option<PathBuf> {
    let title = title.unwrap_or_else(|| "New document".into());
    let name = name.unwrap_or_else(|| "Untitled".into());
    pick_new_folder(&window, &title, &name).await
}

/// Runs the menu item whose keys were pressed in the page. Only Windows
/// needs it: there the page has the keyboard, WebView2 keeps what is typed
/// in it, and the menu never hears its own keys (issue #177). A press goes
/// to the page or to the window around it, never both, so nothing runs
/// twice.
#[tauri::command(async)]
pub fn menu_key<R: Runtime>(app: AppHandle<R>, window: WebviewWindow<R>, id: String) {
    if MENU_KEYS.iter().any(|(known, _)| *known == id) {
        choose(&app, &id, Some(window));
    }
}

/// Opens another window, for the interface's own New Window control.
/// Async, so that it is not made on the thread that handles events (see
/// [`choose`]).
#[tauri::command(async)]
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
