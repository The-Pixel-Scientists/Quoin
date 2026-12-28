// SPDX-License-Identifier: AGPL-3.0-or-later
//! The menu that a right-click in the writing opens (issue #460). The page
//! says what can be done there; the shell draws it as a menu of the
//! system's own, since only that can paste without asking to be allowed.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, Runtime, WebviewWindow, command};

/// What the page hears when one of its own items is chosen.
pub const HERE_EVENT: &str = "menu://here";

/// How the ids of its items start. Their number follows.
pub const HERE_PREFIX: &str = "here-";

/// More than any place has.
const MOST: usize = 60;

/// One line of the menu.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Line {
    /// The system's own.
    Cut,
    Copy,
    Paste,
    Rule,
    /// One of the page's, which `number` names.
    Item {
        number: usize,
        label: String,
    },
    /// A menu inside the menu, of such items.
    More {
        label: String,
        items: Vec<Named>,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Named {
    number: usize,
    label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Chosen {
    pub number: usize,
}

/// The menu that is open, which has to last as long as it is, and the window
/// it was opened in.
pub struct Open<R: Runtime>(Mutex<Option<(Menu<R>, String)>>);

impl<R: Runtime> Default for Open<R> {
    fn default() -> Self {
        Open(Mutex::new(None))
    }
}

/// The number of the page's item that `id` is.
fn number(id: &str) -> Option<usize> {
    id.strip_prefix(HERE_PREFIX)?.parse().ok()
}

/// Tells the page that its item `id` was chosen.
pub fn choose<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let window = app.state::<Open<R>>();
    let window = window.0.lock().unwrap().as_ref().map(|(_, w)| w.clone());
    if let (Some(window), Some(number)) = (window, number(id)) {
        let _ = app.emit_to(window, HERE_EVENT, Chosen { number });
    }
}

/// Opens a menu of `lines` where the pointer is, or at `at` in the page, in
/// its own pixels, when it was asked for with a key.
#[command]
pub async fn menu_here<R: Runtime>(
    window: WebviewWindow<R>,
    lines: Vec<Line>,
    at: Option<(f64, f64)>,
) -> Result<(), String> {
    let count = |l: &Line| match l {
        Line::More { items, .. } => items.len() + 1,
        _ => 1,
    };
    if lines.iter().map(count).sum::<usize>() > MOST {
        return Err("That menu is too long.".into());
    }
    open(&window, &lines, at).map_err(|e| e.to_string())
}

fn open<R: Runtime>(
    window: &WebviewWindow<R>,
    lines: &[Line],
    at: Option<(f64, f64)>,
) -> tauri::Result<()> {
    let app = window.app_handle();
    let menu = build(app, lines)?;
    // Before it opens: on Windows that returns once something is chosen.
    let label = window.label().to_string();
    *app.state::<Open<R>>().0.lock().unwrap() = Some((menu.clone(), label));
    match at {
        Some((x, y)) => window.popup_menu_at(&menu, LogicalPosition::new(x, y)),
        None => window.popup_menu(&menu),
    }
}

fn build<R: Runtime>(app: &AppHandle<R>, lines: &[Line]) -> tauri::Result<Menu<R>> {
    let item = |number: usize, label: &str| {
        // One ampersand would underline the letter after it.
        let label = label.replace('&', "&&");
        let id = format!("{HERE_PREFIX}{number}");
        MenuItem::with_id(app, id, label, true, None::<&str>)
    };
    let menu = Menu::new(app)?;
    for line in lines {
        let made: Box<dyn IsMenuItem<R>> = match line {
            Line::Cut => Box::new(PredefinedMenuItem::cut(app, None)?),
            Line::Copy => Box::new(PredefinedMenuItem::copy(app, None)?),
            Line::Paste => Box::new(PredefinedMenuItem::paste(app, None)?),
            Line::Rule => Box::new(PredefinedMenuItem::separator(app)?),
            Line::Item { number, label } => Box::new(item(*number, label)?),
            Line::More { label, items } => {
                let more = Submenu::new(app, label.replace('&', "&&"), true)?;
                for Named { number, label } in items {
                    more.append(&item(*number, label)?)?;
                }
                Box::new(more)
            }
        };
        menu.append(made.as_ref())?;
    }
    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_page_asks_for() {
        let lines: Vec<Line> = serde_json::from_str(
            r#"[{"kind": "cut"}, {"kind": "rule"}, {"kind": "item", "number": 0, "label": "Comment…"},
                {"kind": "more", "label": "Table", "items": [{"number": 1, "label": "Add row below"}]}]"#,
        )
        .unwrap();
        assert!(matches!(&lines[2], Line::Item { number: 0, label } if label == "Comment…"));
        assert!(matches!(&lines[3], Line::More { items, .. } if items[0].number == 1));
        assert_eq!(number("here-12"), Some(12));
        assert_eq!(number("recent-1"), None);
    }
}
