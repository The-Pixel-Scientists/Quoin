// SPDX-License-Identifier: AGPL-3.0-or-later
//! Quoin for an assistant the person brings themselves, over MCP (issue
//! #50; docs/INTERFACE-PRINCIPLES.md, principle 9).
//!
//! Quoin has no AI in it. Someone who wants an assistant to help can
//! connect their own: the assistant's app starts `quoin --mcp` and talks to
//! it with the Model Context Protocol (protocol.rs). That process passes
//! each call to the Quoin that is open (link.rs), which answers it from the
//! open documents (tools.rs).
//!
//! What it promises:
//!
//! - Off until the person switches it on in Preferences. Off, nothing
//!   listens.
//! - Read only, unless the person also switches on changes. A change is
//!   words or a whole block, goes through the source mapper like the
//!   person's own typing, never touches Typst Quoin leaves alone, and is one
//!   step that Undo takes back.
//! - The window makes the change, not this side: it holds the newest text,
//!   so nothing the person is typing is lost.
//! - Every call shows in Preferences, by tool and outcome. The list is kept
//!   in memory only, and holds no words from a document.

mod link;
mod protocol;
mod tools;

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::document::{Documents, write_atomic};
use crate::editor::{EditorDoc, View};
use link::{Link, Listening};
pub(crate) use tools::Change;
use tools::Wanted;

/// The argument that makes `quoin` serve an assistant app instead of
/// opening a window.
pub const FLAG: &str = "--mcp";

/// Emitted to the window that shows a document, with an [`Asked`].
pub const EDIT_EVENT: &str = "assistant://edit";
/// Emitted to every window when a call has been answered.
pub const CALLED_EVENT: &str = "assistant://called";

/// The app's identifier, which names its config folder.
const IDENTIFIER: &str = "org.thepixelscientists.quoin";
const SETTINGS: &str = "assistant.json";
const LINK: &str = "assistant-link.json";

/// How long a window may take to make a change.
const WINDOW_WAIT: Duration = Duration::from_secs(10);
/// How many calls the activity list keeps.
const CALLS_KEPT: usize = 200;

const NOT_THERE: &str = "Quoin is not open, or its assistant connection is switched off. The \
person can open Quoin and switch it on under Preferences, AI assistant.";
const OFF: &str =
    "Quoin's assistant connection is switched off. The person can switch it on in Preferences.";
const NO_CHANGES: &str = "Changes are switched off for assistants. The person can allow them in \
Quoin, under Preferences, AI assistant. Until then you can read but not change.";
const TOO_LATE: &str = "Quoin's window did not answer in time. Read the text again to see whether \
the change was made before you try once more.";
const MOVED_ON: &str = "The text has changed since you read it, so nothing was changed. Read it \
again, then try once more.";
const BUSY: &str = "The person is in the middle of something in that text, such as adding a \
footnote, so nothing was changed. Try once more in a little while.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// An assistant may connect.
    enabled: bool,
    /// It may change documents too. Counts only while `enabled`.
    changes: bool,
}

impl Settings {
    fn load(file: &Path) -> Self {
        let kept: Self = fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        kept.with(None, None)
    }

    /// Either switch changed, or both. The connection going off takes
    /// changes off with it.
    fn with(self, enabled: Option<bool>, changes: Option<bool>) -> Self {
        let enabled = enabled.unwrap_or(self.enabled);
        Self {
            enabled,
            changes: enabled && changes.unwrap_or(self.changes),
        }
    }
}

/// One call, for the activity list. Never what it said or was told.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Called {
    /// Milliseconds since 1970.
    at: u64,
    tool: String,
    outcome: &'static str,
}

/// What the interface shows in Preferences.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    changes: bool,
    /// What to paste into an assistant app's settings.
    config: Value,
    /// Newest first.
    calls: Vec<Called>,
}

/// Tells a window that an assistant asked for a change to `file`. The
/// window asks for it back as the edit `{op: "assistant", id}`.
#[derive(Clone, Debug, Serialize)]
struct Asked {
    id: u64,
    file: String,
}

/// A change waiting for its window.
struct Pending {
    label: String,
    file: String,
    wanted: Wanted,
    /// What to tell the assistant once the window has kept the change.
    made: Option<Value>,
    tell: mpsc::Sender<Result<Value, String>>,
}

/// The connection's state, managed by Tauri.
#[derive(Default)]
pub struct Assistant {
    folder: Option<PathBuf>,
    settings: Mutex<Settings>,
    listening: Mutex<Option<Listening>>,
    calls: Mutex<VecDeque<Called>>,
    pending: Mutex<HashMap<u64, Pending>>,
    next: AtomicU64,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Assistant {
    pub fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        let folder = app.path().app_config_dir().ok();
        let settings = folder
            .as_deref()
            .map(|f| Settings::load(&f.join(SETTINGS)))
            .unwrap_or_default();
        Self {
            folder,
            settings: Mutex::new(settings),
            ..Self::default()
        }
    }

    fn settings(&self) -> Settings {
        *held(&self.settings)
    }

    fn status(&self) -> Status {
        let Settings { enabled, changes } = self.settings();
        Status {
            enabled,
            changes,
            config: json!({"mcpServers": {"quoin": {"command": program(), "args": [FLAG]}}}),
            calls: held(&self.calls).iter().rev().cloned().collect(),
        }
    }

    fn note(&self, tool: &str, outcome: &'static str) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let mut calls = held(&self.calls);
        if calls.len() == CALLS_KEPT {
            calls.pop_front();
        }
        calls.push_back(Called {
            at,
            tool: tool.to_string(),
            outcome,
        });
    }

    /// Runs a tool, if the switches allow it, and gives its MCP result.
    /// `tell` hands a change to a window.
    fn run(
        &self,
        documents: &Documents,
        tool: &str,
        args: Value,
        tell: &dyn Fn(&str, Asked) -> Result<(), String>,
    ) -> Value {
        let settings = self.settings();
        let answer = if !settings.enabled {
            Err(OFF.to_string())
        } else if tools::changes_documents(tool) && !settings.changes {
            Err(NO_CHANGES.to_string())
        } else {
            tools::run(documents, tool, args, &|label, file, wanted| {
                self.ask_window(label, file, wanted, tell)
            })
        };
        self.note(tool, if answer.is_ok() { "Done" } else { "Refused" });
        tools::result(answer)
    }

    fn ask_window(
        &self,
        label: &str,
        file: &str,
        wanted: Wanted,
        tell: &dyn Fn(&str, Asked) -> Result<(), String>,
    ) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        held(&self.pending).insert(
            id,
            Pending {
                label: label.to_string(),
                file: file.to_string(),
                wanted,
                made: None,
                tell: tx,
            },
        );
        let asked = Asked {
            id,
            file: file.to_string(),
        };
        let answer = tell(label, asked)
            .and_then(|()| rx.recv_timeout(WINDOW_WAIT).map_err(|_| TOO_LATE.into()));
        // Gone from here, a window that wakes up late changes nothing.
        held(&self.pending).remove(&id);
        answer?
    }

    /// Makes change `id` on the text its window holds. The assistant hears
    /// once the window says it kept it ([`Assistant::kept`]), or at once
    /// when the change is refused.
    pub(crate) fn make(
        &self,
        id: u64,
        label: &str,
        file: &str,
        doc: &mut EditorDoc,
    ) -> Result<View, String> {
        let mut all = held(&self.pending);
        let pending = all
            .get_mut(&id)
            .filter(|p| p.label == label && p.file == file && p.made.is_none())
            .ok_or("That change is no longer asked for.")?;
        let had = doc.view(None).blocks;
        let same_text = |r: &String| *r == tools::revision(doc.source());
        let made = if !self.settings().changes {
            Err(NO_CHANGES.to_string())
        } else if !pending.wanted.revision.as_ref().is_none_or(same_text) {
            Err(MOVED_ON.to_string())
        } else {
            doc.assistant(&pending.wanted.change)
                .map_err(tools::refusal)
        };
        match made {
            Ok(view) => {
                // The blocks that read differently now, for the assistant to
                // check and to number its next change by.
                let shared = |a: &quoin_source::BlockView, b: &quoin_source::BlockView| {
                    a.kind == b.kind && a.reading() == b.reading()
                };
                let head = had
                    .iter()
                    .zip(&view.blocks)
                    .take_while(|(a, b)| shared(a, b))
                    .count();
                let most = had.len().min(view.blocks.len()) - head;
                let tail = had
                    .iter()
                    .rev()
                    .zip(view.blocks.iter().rev())
                    .take(most)
                    .take_while(|(a, b)| shared(a, b))
                    .count();
                let changed: Vec<Value> = view.blocks[head..view.blocks.len() - tail]
                    .iter()
                    .filter(|b| !matches!(b.kind, quoin_source::BlockKindView::Break))
                    .map(tools::block)
                    .collect();
                pending.made = Some(json!({
                    "revision": tools::revision(&view.source),
                    "changed": changed,
                    "saved": false,
                }));
                Ok(view)
            }
            Err(why) => {
                let _ = pending.tell.send(Err(why.clone()));
                Err(why)
            }
        }
    }

    /// The window kept change `id`, or let it go because the person had
    /// typed on, or is `busy` in a dialog that remembers a place in the text.
    fn kept(&self, id: u64, label: &str, kept: bool, busy: bool) {
        let all = held(&self.pending);
        let Some(pending) = all.get(&id).filter(|p| p.label == label) else {
            return;
        };
        let answer = match &pending.made {
            Some(now) if kept => Ok(now.clone()),
            _ if busy => Err(BUSY.to_string()),
            _ => Err(MOVED_ON.to_string()),
        };
        let _ = pending.tell.send(answer);
    }

    /// Stops listening and takes the link file away.
    pub fn stop(&self) {
        if held(&self.listening).take().is_some()
            && let Some(folder) = &self.folder
        {
            let _ = fs::remove_file(folder.join(LINK));
        }
    }
}

/// The program an assistant app starts. An AppImage unpacks itself
/// somewhere new each time, so it is named by its own file.
fn program() -> String {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok()) // nosemgrep: rust.lang.security.current-exe.current-exe (shown to the person to paste; never trusted)
        .map_or_else(|| "quoin".into(), |p| p.to_string_lossy().into_owned())
}

/// Listens for the assistant's app if the switch is on, and stops if not.
pub fn follow_switch<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let assistant = app.state::<Assistant>();
    if !assistant.settings().enabled {
        assistant.stop();
        return Ok(());
    }
    let mut listening = held(&assistant.listening);
    if listening.is_some() {
        return Ok(());
    }
    let folder = assistant
        .folder
        .as_deref()
        .ok_or("There is no settings folder to use.")?;
    let handle = app.clone();
    let started = link::listen(Arc::new(move |tool, args| {
        let tell = |label: &str, asked: Asked| {
            handle
                .emit_to(label, EDIT_EVENT, asked)
                .map_err(|e| e.to_string())
        };
        let result =
            handle
                .state::<Assistant>()
                .run(&handle.state::<Documents>(), tool, args, &tell);
        let _ = handle.emit(CALLED_EVENT, ());
        result
    }))
    .map_err(|e| format!("The assistant connection could not start: {e}"))?;
    started
        .link
        .save(&folder.join(LINK))
        .map_err(|e| format!("The assistant connection could not start: {e}"))?;
    *listening = Some(started);
    Ok(())
}

/// The switches, what to paste, and what has been asked for.
#[tauri::command]
pub fn assistant_status(assistant: tauri::State<'_, Assistant>) -> Status {
    assistant.status()
}

/// Turns either switch. What is left out stays as it was.
#[tauri::command]
pub fn set_assistant<R: Runtime>(
    app: AppHandle<R>,
    assistant: tauri::State<'_, Assistant>,
    enabled: Option<bool>,
    changes: Option<bool>,
) -> Result<Status, String> {
    let before = assistant.settings();
    let now = before.with(enabled, changes);
    *held(&assistant.settings) = now;
    let done = follow_switch(&app).and_then(|()| match &assistant.folder {
        Some(folder) => write_atomic(&folder.join(SETTINGS), json!(now).to_string().as_bytes())
            .map_err(|e| format!("The choice could not be kept: {e}")),
        None => Ok(()),
    });
    if let Err(why) = done {
        *held(&assistant.settings) = before;
        let _ = follow_switch(&app);
        return Err(why);
    }
    Ok(assistant.status())
}

/// The window says whether it kept the change it was asked for.
#[tauri::command]
pub fn assistant_kept<R: Runtime>(
    window: WebviewWindow<R>,
    assistant: tauri::State<'_, Assistant>,
    id: u64,
    kept: bool,
    busy: Option<bool>,
) {
    assistant.kept(id, window.label(), kept, busy.unwrap_or(false));
}

/// `quoin --mcp`: serves an assistant's app over standard input and output
/// until it hangs up. Opens no window.
pub fn serve_app() {
    let link = dirs::config_dir().map(|d| d.join(IDENTIFIER).join(LINK));
    let call = |tool: &str, args: Value| {
        link.as_deref()
            .and_then(Link::load)
            .and_then(|link| link::call(&link, tool, args).ok())
            .unwrap_or_else(|| tools::result(Err(NOT_THERE.into())))
    };
    if let Err(e) = protocol::serve(std::io::stdin().lock(), std::io::stdout().lock(), &call) {
        eprintln!("quoin: the assistant connection ended: {e}");
    }
}

#[cfg(test)]
mod tests;
