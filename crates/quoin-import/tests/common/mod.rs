// SPDX-License-Identifier: AGPL-3.0-or-later
#![allow(dead_code)] // Each test file uses some of these.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use quoin_compile::{Compiler, Level, Location};
use quoin_import::Imported;
use quoin_source::{Config, Document};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder that goes when the test ends.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("quoin-import-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What an import promises: it compiles, and past the settings and styles at the top
/// the visual editor can edit all of it but lines and unnumbered matrices.
#[track_caller]
pub fn check(imported: &Imported) {
    let folder = Folder::new();
    folder.write("main.typ", imported.main.as_bytes());
    for (path, bytes) in &imported.files {
        folder.write(path, bytes);
    }
    let location = Location::find(&folder.0).unwrap();
    let compiled = Compiler::open(&location)
        .unwrap()
        .compile(&Default::default());
    let errors: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| matches!(d.severity, Level::Error))
        .collect();
    let main: String = imported.main.chars().take(3000).collect();
    assert!(
        errors.is_empty(),
        "{:?} at {:?} in\n{main}",
        errors.first(),
        errors
            .first()
            .and_then(|e| e.range)
            .map(|(a, b)| &imported.main[a.saturating_sub(12)..b])
    );

    let mut config = Config::default();
    config.add_own_styles(&styles(imported));
    let names = config.own_styles.iter().map(|s| s.name.as_str());
    let starts: Vec<String> = (names.chain(
        [quoin_source::round_blocks(quoin_source::TOGETHER)]
            .into_iter()
            .chain(quoin_source::COLUMNS.map(quoin_source::round_blocks)),
    ))
    .map(|name| format!("#{name}["))
    .collect();
    let doc = Document::open(imported.main.as_str(), config);
    // Pages that count from the start again have a dialog of their own.
    let restarts = doc.restarts();
    let again = |t: &str| {
        restarts
            .iter()
            .any(|(at, ..)| doc.source()[at.clone()] == *t.trim_end())
    };
    let locked: Vec<&str> = doc
        .locked_texts()
        .into_iter()
        .filter(|t| {
            !t.starts_with("#set ")
                // The ends of a box, which the editor draws.
                && *t != "]"
                && !starts.iter().any(|start| start == t)
                && !t.starts_with("#import ")
                && !again(t)
                && !t.starts_with("#show selector(heading).or(title): set ")
                && !t.starts_with("#show title: set align(")
                && !t.starts_with("#show heading.where(level: ")
                && *t != quoin_source::TITLE_ACROSS.trim_end()
                && !t.starts_with("#show math.equation")
                && *t != quoin_source::LONG_TABLES.trim_end()
                && *t != quoin_source::CAPTIONS_ABOVE.trim_end()
                && *t != quoin_source::TOGETHER_FITS.trim_end()
                && *t != quoin_source::EVEN_COLUMNS.trim_end()
                && *t != quoin_source::LIGHT_WORDS.trim_end()
                && *t != quoin_source::CHAPTERS.trim_end()
                && !quoin_source::ITEMS.lines().any(|rule| rule == *t)
                && !(t.starts_with("#show <") && t.ends_with(">: set heading(numbering: none)"))
                && !t.starts_with("#show \"\\t\": h(")
                && !t.starts_with("#show par: it => { let tab(c) ")
                && !t.starts_with("#show link: ")
                && !t.starts_with("#show list: it => if it.body-indent ")
                && !t.starts_with("#show table: ")
                && !t.starts_with("#show table.cell: ")
                && !t.starts_with("#line(")
                // What the contents dialog and an added appendix write too.
                && !t.starts_with("figure.where(kind: ")
                && *t != "#counter(heading).update(0)"
                && !t.contains("#none")
        })
        .collect();
    assert!(locked.is_empty(), "locked {:?} in\n{main}", locked.first());
}

/// The file of the styles an import made, or nothing.
pub fn styles(imported: &Imported) -> String {
    let file = (imported.files.iter()).find(|(path, _)| path == quoin_source::STYLES_FILE);
    file.map_or(String::new(), |(_, bytes)| {
        String::from_utf8(bytes.clone()).unwrap()
    })
}
