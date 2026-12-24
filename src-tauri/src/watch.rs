// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notices when files in an open document change outside Quoin, such as
//! from another editor, a git pull or a synced folder (issue #14).
//!
//! Changes are gathered for a short quiet spell, so a save that writes
//! several files arrives as one event. Quoin's own saves are left out. The
//! compiler then reads the files again, and the window gets a
//! `document://changed` event naming the files, so the interface can load
//! the new text or say that the file changed under unsaved edits.

use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;

/// Emitted to one window with a [`Changed`].
pub const CHANGED_EVENT: &str = "document://changed";

/// How long the folder must be quiet before changes are passed on.
const QUIET: Duration = Duration::from_millis(150);

/// How long after Quoin writes a file its own change events are ignored.
const OWN_WRITE: Duration = Duration::from_secs(2);

/// Files Quoin itself has just written.
pub type OwnWrites = Arc<Mutex<HashMap<PathBuf, OwnWrite>>>;

/// When Quoin wrote a file, and a mark of what it wrote.
#[derive(Clone, Copy, Debug)]
pub struct OwnWrite {
    pub at: Instant,
    mark: u64,
}

impl OwnWrite {
    pub fn now(bytes: &[u8]) -> Self {
        Self {
            at: Instant::now(),
            mark: mark(bytes),
        }
    }
}

fn mark(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// Changed files, relative to the document folder, with forward slashes.
    pub files: Vec<String>,
}

/// Keeps a folder watched until dropped.
pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// The path of a change relative to `root`, if it is one the interface
/// should hear about: not hidden, not in a build folder, not a temporary
/// file, and not one that Quoin wrote a moment ago and that is still as
/// Quoin wrote it. Another program may write it just after.
pub fn relevant(
    root: &Path,
    path: &Path,
    own: &HashMap<PathBuf, OwnWrite>,
    now: Instant,
) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for c in rel.components() {
        let Component::Normal(name) = c else {
            return None;
        };
        let name = name.to_string_lossy();
        if name.starts_with('.') || crate::document::SKIPPED_FOLDERS.contains(&name.as_ref()) {
            return None;
        }
        parts.push(name.into_owned());
    }
    let last = parts.last()?;
    if last.ends_with(".quoin-tmp") || last.ends_with('~') {
        return None;
    }
    if own.get(path).is_some_and(|w| {
        now.saturating_duration_since(w.at) < OWN_WRITE
            && std::fs::read(path).is_ok_and(|b| mark(&b) == w.mark)
    }) {
        return None;
    }
    Some(parts.join("/"))
}

/// Watches `root` and calls `changed` with each quiet-spell's changes.
pub fn start(
    root: PathBuf,
    own: OwnWrites,
    changed: impl Fn(Changed) + Send + 'static,
) -> notify::Result<Watch> {
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && !matches!(event.kind, notify::EventKind::Access(_))
        {
            for path in event.paths {
                let _ = tx.send(path);
            }
        }
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;
    std::thread::Builder::new()
        .name("document-watch".into())
        .spawn(move || {
            // Ends when the watcher, and with it the sender, is dropped.
            while let Ok(first) = rx.recv() {
                let mut paths = vec![first];
                while let Ok(more) = rx.recv_timeout(QUIET) {
                    paths.push(more);
                }
                let now = Instant::now();
                let own = own.lock().map(|o| o.clone()).unwrap_or_default();
                let files: BTreeSet<String> = paths
                    .iter()
                    .filter_map(|p| relevant(&root, p, &own, now))
                    .collect();
                if !files.is_empty() {
                    changed(Changed {
                        files: files.into_iter().collect(),
                    });
                }
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok(Watch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_persons_own_files_count() {
        let root = Path::new("/docs/thesis");
        let now = Instant::now();
        let mut own = HashMap::new();
        let check =
            |p: &str, own: &HashMap<PathBuf, OwnWrite>| relevant(root, &root.join(p), own, now);
        assert_eq!(
            check("chapters/one.typ", &own).as_deref(),
            Some("chapters/one.typ")
        );
        assert_eq!(check("refs.bib", &own).as_deref(), Some("refs.bib"));
        for skipped in [
            ".git/index",
            "target/x",
            "node_modules/a/b.js",
            "main.typ.quoin-tmp",
            "main.typ~",
            ".DS_Store",
        ] {
            assert_eq!(check(skipped, &own), None, "{skipped}");
        }
        assert_eq!(
            relevant(root, Path::new("/elsewhere/a.typ"), &own, now),
            None
        );

        // Quoin's own saves are told by what is in the file, on a real disk.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.typ");
        std::fs::write(&file, "as Quoin wrote it").unwrap();
        let mut saved = OwnWrite::now(b"as Quoin wrote it");
        own.insert(file.clone(), saved);
        let check = |own: &HashMap<PathBuf, OwnWrite>, now| relevant(dir.path(), &file, own, now);
        assert_eq!(check(&own, saved.at), None, "Quoin's own save");
        std::fs::write(&file, "changed straight after").unwrap();
        assert!(
            check(&own, saved.at).is_some(),
            "someone else's change just after a save"
        );
        saved.mark = mark(b"changed straight after");
        own.insert(file.clone(), saved);
        assert!(
            check(&own, saved.at + OWN_WRITE).is_some(),
            "an old save no longer hides a change"
        );
    }

    #[test]
    fn a_change_on_disk_is_reported_once_quiet() {
        let dir = std::env::temp_dir().join(format!("quoin-watch-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let own: OwnWrites = Arc::default();
        let (tx, rx) = mpsc::channel();
        let watch = start(dir.clone(), own.clone(), move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        // Give the watcher a moment to settle before the first change.
        std::thread::sleep(Duration::from_millis(200));

        own.lock()
            .unwrap()
            .insert(dir.join("ours.typ"), OwnWrite::now(b"by Quoin"));
        std::fs::write(dir.join("ours.typ"), "by Quoin").unwrap();
        std::fs::write(dir.join("theirs.typ"), "by someone else").unwrap();
        let got = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("a change event");
        assert_eq!(got.files, vec!["theirs.typ".to_string()]);
        drop(watch);
        let _ = std::fs::remove_dir_all(dir);
    }
}
