// SPDX-License-Identifier: AGPL-3.0-or-later
//! Asks before a window with unsaved writing closes, or the app quits.
//!
//! The page tells the shell whether its window holds unsaved work with
//! `set_unsaved`. Closing such a window is held and the window gets
//! [`CLOSE_EVENT`]; the page asks the person and then calls `close_window`
//! to let it go, or does nothing to keep it. A window that never calls
//! `set_unsaved` closes as before, so an older page can never get stuck.

use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow, Window, WindowEvent};

/// Sent to a window whose closing is held. `quitting` is true when the
/// whole app is quitting; pass it back to `close_window`.
pub const CLOSE_EVENT: &str = "window://close-requested";

/// Keeps every window on Quoin's own page. A document may hold links, and the
/// pages show them. The interface leads nowhere when one is pressed, but the
/// web view has ways of its own, such as Open Link in its menu, and a window
/// that went would take unsaved writing with it.
pub fn stay<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("stay")
        .on_navigation(|_, url| is_own(url, tauri::is_dev()))
        .build()
}

fn is_own(url: &tauri::Url, dev: bool) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost")) => true,
        // While Quoin is being worked on, its page comes from a server here.
        ("http", Some("localhost")) => dev,
        _ => url.as_str() == "about:blank",
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CloseRequest {
    pub quitting: bool,
}

/// Which windows hold unsaved work, and which the page has let go.
#[derive(Default)]
pub struct Guard {
    inner: Mutex<State>,
}

#[derive(Default)]
struct State {
    unsaved: BTreeSet<String>,
    released: BTreeSet<String>,
}

impl Guard {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set(&self, label: &str, unsaved: bool) {
        let mut s = self.state();
        if unsaved {
            s.unsaved.insert(label.to_string());
        } else {
            s.unsaved.remove(label);
        }
    }

    /// True when closing `label` should wait for the page.
    pub fn holds(&self, label: &str) -> bool {
        let s = self.state();
        s.unsaved.contains(label) && !s.released.contains(label)
    }

    /// Lets `label` close.
    pub fn release(&self, label: &str) {
        let mut s = self.state();
        s.unsaved.remove(label);
        s.released.insert(label.to_string());
    }

    /// Forgets a window that has gone.
    pub fn forget(&self, label: &str) {
        let mut s = self.state();
        s.unsaved.remove(label);
        s.released.remove(label);
    }

    /// The unsaved windows still held, `front` first when it is one.
    pub fn held(&self, front: Option<&str>) -> Vec<String> {
        let s = self.state();
        let mut held: Vec<String> = s
            .unsaved
            .iter()
            .filter(|l| !s.released.contains(*l))
            .cloned()
            .collect();
        if let Some(i) = front.and_then(|f| held.iter().position(|l| l == f)) {
            let first = held.remove(i);
            held.insert(0, first);
        }
        held
    }
}

/// Holds a close for an unsaved window. Call from `on_window_event`.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let app = window.app_handle();
    let Some(guard) = app.try_state::<Guard>() else {
        return;
    };
    match event {
        WindowEvent::CloseRequested { api, .. } if guard.holds(window.label()) => {
            api.prevent_close();
            ask(app, window.label(), false);
        }
        WindowEvent::Destroyed => guard.forget(window.label()),
        _ => {}
    }
}

/// Holds a quit while any window is unsaved, and asks the front one first.
/// Returns true when the quit was held.
pub fn hold_exit<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(guard) = app.try_state::<Guard>() else {
        return false;
    };
    let front = crate::menu::front_window(app).map(|w| w.label().to_string());
    match guard.held(front.as_deref()).first() {
        Some(label) => {
            ask(app, label, true);
            true
        }
        None => false,
    }
}

fn ask<R: Runtime>(app: &AppHandle<R>, label: &str, quitting: bool) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.emit_to(label, CLOSE_EVENT, CloseRequest { quitting });
    }
}

/// The page says whether its window holds unsaved work.
#[tauri::command]
pub fn set_unsaved<R: Runtime>(
    window: WebviewWindow<R>,
    guard: tauri::State<'_, Guard>,
    unsaved: bool,
) {
    guard.set(window.label(), unsaved);
}

/// The page lets its window close after asking. With `quit`, as passed in
/// the close request, the app carries on quitting: the next unsaved window
/// is asked, or the app exits when there is none.
#[tauri::command]
pub fn close_window<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    guard: tauri::State<'_, Guard>,
    quit: Option<bool>,
) {
    guard.release(window.label());
    if let Some(unsaved) = app.try_state::<crate::unsaved::Unsaved>() {
        unsaved.closing(window.label());
    }
    if quit.unwrap_or(false) {
        if let Some(next) = guard.held(None).first() {
            let _ = window.close();
            ask(&app, next, true);
        } else {
            app.exit(0);
        }
    } else {
        let _ = window.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_stays_on_quoins_own_page() {
        let own = |url: &str, dev| is_own(&url.parse().unwrap(), dev);
        for page in [
            "tauri://localhost/",
            "http://tauri.localhost/index.html",
            "about:blank",
        ] {
            assert!(own(page, false), "{page}");
        }
        for away in [
            "https://example.com/",
            "http://localhost:5174/",
            "http://tauri.localhost.example.com/",
            "tauri://example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
        ] {
            assert!(!own(away, false), "{away}");
        }
        assert!(own("http://localhost:5174/", true));
    }

    #[test]
    fn only_unsaved_windows_are_held_until_released() {
        let guard = Guard::default();
        assert!(
            !guard.holds("main"),
            "a page that never says closes as before"
        );
        guard.set("main", true);
        assert!(guard.holds("main"));
        guard.set("main", false);
        assert!(!guard.holds("main"));
        guard.set("main", true);
        guard.release("main");
        assert!(!guard.holds("main"));
        guard.forget("main");
        guard.set("main", true);
        assert!(
            guard.holds("main"),
            "a new window of the same name starts afresh"
        );
    }

    #[test]
    fn quitting_asks_the_front_window_first() {
        let guard = Guard::default();
        guard.set("main", true);
        guard.set("main-2", true);
        guard.set("main-3", true);
        assert_eq!(guard.held(Some("main-3"))[0], "main-3");
        assert_eq!(guard.held(Some("other"))[0], "main");
        guard.release("main");
        assert_eq!(guard.held(None), vec!["main-2", "main-3"]);
    }
}
