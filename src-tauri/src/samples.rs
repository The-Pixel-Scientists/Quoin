// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sample documents, opened from the start screen (issue #38). Each is a
//! whole document folder built into the app. Opening one copies it into
//! `Quoin samples` in the person's Documents folder, so it is an ordinary
//! document to change and save; opening it again opens that copy.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use quoin_compile::data::{DATA_FILE, DATA_LIBRARY};
use quoin_compile::{Location, MAIN_FILE};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::document::{self, DocumentInfo, SETTINGS_FILE, write_atomic};
use crate::starters::STARTER_SETTINGS;

/// The folder in Documents that samples are copied into.
pub const FOLDER: &str = "Quoin samples";

pub struct Sample {
    pub id: &'static str,
    /// Its name in the interface, and its folder's.
    pub name: &'static str,
    pub description: &'static str,
    /// Its files beside the settings, by path in the folder.
    pub files: &'static [(&'static str, &'static [u8])],
}

pub const SAMPLES: &[Sample] = &[
    Sample {
        id: "report",
        name: "Walking to school",
        description: "A short report with a table and a chart drawn from a data file, an equation and citations.",
        files: &[
            (MAIN_FILE, include_bytes!("../samples/report/main.typ")),
            ("look.typ", include_bytes!("../samples/report/look.typ")),
            (
                "sources.bib",
                include_bytes!("../samples/report/sources.bib"),
            ),
            (
                "walking.csv",
                include_bytes!("../samples/report/walking.csv"),
            ),
            (DATA_FILE, DATA_LIBRARY.as_bytes()),
        ],
    },
    Sample {
        id: "talk",
        name: "A garden behind the library",
        description: "A talk to export as PowerPoint slides: a heading for each slide, and footnotes for speaker notes.",
        files: &[
            (MAIN_FILE, include_bytes!("../samples/talk/main.typ")),
            ("look.typ", include_bytes!("../samples/talk/look.typ")),
            ("plan.svg", include_bytes!("../samples/talk/plan.svg")),
        ],
    },
];

/// One sample as the page lists it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SampleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

/// One copy is made at a time: a second click on a sample finds the first
/// one's copy whole, not half written (issue #182).
static COPYING: Mutex<()> = Mutex::new(());

/// The copy of `sample` under `base`, made now if there is none. A folder
/// of the same name that holds something else is left alone.
fn copy(sample: &Sample, base: &Path) -> Result<PathBuf, String> {
    let _one = COPYING.lock().unwrap_or_else(|p| p.into_inner());
    let mut folder = base.join(sample.name);
    let mut n = 2;
    while folder.exists() {
        if folder.join(MAIN_FILE).is_file() {
            return Ok(folder);
        }
        folder = base.join(format!("{} {n}", sample.name));
        n += 1;
    }
    fs::create_dir_all(&folder).map_err(crate::words::words)?;
    // The main file goes last: a copy that has it is whole.
    let settings = (SETTINGS_FILE, STARTER_SETTINGS.as_bytes());
    let files = sample.files.iter().copied().chain([settings]);
    let (main, others): (Vec<_>, Vec<_>) = files.partition(|(name, _)| *name == MAIN_FILE);
    for (name, bytes) in others.into_iter().chain(main) {
        write_atomic(&folder.join(name), bytes).map_err(crate::words::words)?;
    }
    Ok(folder)
}

#[tauri::command]
pub fn samples() -> Vec<SampleInfo> {
    SAMPLES
        .iter()
        .map(|s| SampleInfo {
            id: s.id,
            name: s.name,
            description: s.description,
        })
        .collect()
}

/// Opens the person's copy of a sample, making it first if need be.
#[tauri::command]
pub async fn open_sample<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    id: String,
) -> Result<DocumentInfo, String> {
    let sample = SAMPLES
        .iter()
        .find(|s| s.id == id)
        .ok_or("There is no such sample.")?;
    // Some Linux desktops name no Documents folder.
    let base = app
        .path()
        .document_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?
        .join(FOLDER);
    let folder = copy(sample, &base)?;
    let location = Location::find(&folder).map_err(|e| e.to_string())?;
    document::open_in(&app, &window, location).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use quoin_compile::{Compiler, ExportFormat, PdfKind};
    use std::collections::HashSet;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quoin-sample-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn every_sample_compiles_cleanly_and_is_accessible() {
        let base = temp("compile");
        for sample in SAMPLES {
            let folder = copy(sample, &base).unwrap();
            let mut compiler = Compiler::open(&Location::find(&folder).unwrap()).unwrap();
            let compiled = compiler.compile(&HashSet::new());
            assert!(
                compiled.diagnostics.is_empty(),
                "{}: {:?}",
                sample.id,
                compiled.diagnostics
            );
            for format in [
                ExportFormat::Pdf {
                    standard: Some(PdfKind::Ua1),
                },
                ExportFormat::Docx,
                ExportFormat::Pptx,
                ExportFormat::Epub,
            ] {
                if let Err(e) = compiler.export(&format) {
                    panic!("{} as {format:?}: {e:?}", sample.id);
                }
            }
        }
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn clicking_a_sample_several_times_at_once_makes_one_copy() {
        let base = temp("clicks");
        let folders: HashSet<PathBuf> = std::thread::scope(|s| {
            let clicks: Vec<_> = (0..8)
                .map(|_| s.spawn(|| copy(&SAMPLES[1], &base).unwrap()))
                .collect();
            clicks.into_iter().map(|c| c.join().unwrap()).collect()
        });
        assert_eq!(folders, HashSet::from([base.join(SAMPLES[1].name)]));
        assert_eq!(fs::read_dir(&base).unwrap().count(), 1);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_sample_is_copied_once_and_then_opened_as_it_was_left() {
        let base = temp("copy");
        // Something else of the person's has the first name.
        fs::create_dir_all(base.join(SAMPLES[0].name)).unwrap();
        fs::write(base.join(SAMPLES[0].name).join("notes.txt"), "mine").unwrap();
        let folder = copy(&SAMPLES[0], &base).unwrap();
        assert_eq!(folder, base.join(format!("{} 2", SAMPLES[0].name)));
        assert!(folder.join(SETTINGS_FILE).is_file());
        fs::write(folder.join(MAIN_FILE), "Changed").unwrap();
        assert_eq!(copy(&SAMPLES[0], &base).unwrap(), folder);
        assert_eq!(
            fs::read_to_string(folder.join(MAIN_FILE)).unwrap(),
            "Changed"
        );
        fs::remove_dir_all(&base).unwrap();
    }
}
