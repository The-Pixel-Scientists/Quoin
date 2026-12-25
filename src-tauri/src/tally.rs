// SPDX-License-Identifier: AGPL-3.0-or-later
//! Figures from Tally (#286). A Tally project holds the figures of its
//! Report, each found by name (docs/FIGURES.md in Tally's repository says
//! how). A document takes the analyses it uses: they are copied into
//! `tally/` in its folder, with how each was made, and the page reads them
//! as it reads any live data. So it compiles without Tally, on any computer.
//!
//! When the analyses are run again and the project is saved, Quoin says so
//! and shows what differs. The copy changes only when the writer takes the
//! newer figures: no number moves while someone writes.
//!
//! Where the project is stays with this computer. When it is beside the
//! document or in it, the way there is also in `.quoin/tally.json`, so that
//! the two can be moved together. That never leads to another drive or
//! computer, since a document may come from anyone, and never from further
//! up, since the names of other folders are no reader's business.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use quoin_source::DataItem;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::dialogs::{self, Pick, Start};
use crate::document::{Documents, Open, write_atomic};
use crate::editor::EditorDoc;
use crate::words::words;

const FORMAT: &str = "tally-figures";
const VERSION: u64 = 1;
/// The figures in a `.tally` file, which is a zip.
const MEMBER: &str = "figures.json";
/// Where the document keeps the figures it took.
const FOLDER: &str = "tally";
/// The way to each project from the document's folder.
const LINKS: &str = ".quoin/tally.json";
/// The most a project's figures may be, as Tally has it too.
const MOST: u64 = 128 << 20;
const MOST_PICTURE: usize = 2_000_000;
const EXTENSIONS: [&str; 2] = ["tally", "json"];

type Results = Map<String, Value>;

/// The figures of one project, or those a document took from it.
#[derive(Debug, Clone)]
struct Figures {
    name: String,
    engine: String,
    saved_at: String,
    results: Results,
    /// A mark of the file they were read from.
    stamp: String,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn stamp(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// What is in the figures `bytes`. `file` is what to call them.
fn parse(bytes: &[u8], file: &str) -> Result<Figures, String> {
    let all: Value = serde_json::from_slice(bytes)
        .map_err(|_| format!("The figures in {file} are damaged. Save them from Tally again."))?;
    if text(&all, "format") != FORMAT {
        return Err(format!("{file} has no figures from Tally in it."));
    }
    if all.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err(format!(
            "{file} was saved by a newer Tally than this Quoin can read. Update Quoin to use it."
        ));
    }
    if !text(&all, "problem").is_empty() {
        return Err(format!(
            "Tally could not write the figures in {file}. Open it in Tally and save it again. It said: {}",
            text(&all, "problem")
        ));
    }
    let Some(Value::Object(results)) = all.get("results") else {
        return Err(format!("{file} has no figures from Tally in it."));
    };
    Ok(Figures {
        name: text(&all, "name").to_string(),
        engine: text(&all, "engine").to_string(),
        saved_at: text(&all, "saved_at").to_string(),
        // A name goes into those of files.
        results: results
            .iter()
            .filter(|(id, r)| is_id(id) && r.is_object())
            .map(|(id, r)| (id.clone(), r.clone()))
            .collect(),
        stamp: stamp(bytes),
    })
}

fn is_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn has_extension(path: &Path, one: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(one))
}

/// The figures in a project Tally saved, or in a file of figures alone.
fn read_project(path: &Path) -> Result<Figures, String> {
    let name = file_name(path);
    let cannot = |e| format!("{name} cannot be read: {}", words(e));
    let file = fs::File::open(path).map_err(cannot)?;
    if !file.metadata().map_err(cannot)?.is_file() {
        return Err(format!("{name} is not a Tally project."));
    }
    let mut bytes = Vec::new();
    if has_extension(path, "tally") {
        let mut zip = zip::ZipArchive::new(file).map_err(|_| {
            format!("{name} is damaged, or is not a Tally project. Open it in Tally to see.")
        })?;
        let figures = match zip.by_name(MEMBER) {
            Ok(figures) => figures,
            Err(zip::result::ZipError::FileNotFound) => {
                return Err(format!(
                    "{name} was saved by a Tally that did not yet keep figures for Quoin. Open it in Tally and save it again."
                ));
            }
            Err(_) => return Err(format!("{name} is damaged. Save it from Tally again.")),
        };
        figures
            .take(MOST + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| format!("{name} is damaged. Save it from Tally again."))?;
    } else {
        file.take(MOST + 1)
            .read_to_end(&mut bytes)
            .map_err(cannot)?;
    }
    if bytes.len() as u64 > MOST {
        return Err(format!("{name} is larger than Quoin will read."));
    }
    parse(&bytes, &name)
}

/// Whether `svg` is only a drawing: no script, and nothing fetched from
/// anywhere. A project may come from anyone, and the picture goes on into
/// web pages and e-books.
fn is_drawing(svg: &str) -> bool {
    let own = |link: &str| {
        let link = link.trim_start().trim_start_matches(['"', '\'']);
        link.starts_with('#') || link.starts_with("data:image/")
    };
    let styled = |s: &str| {
        let s = s.to_ascii_lowercase();
        !s.contains("@import") && s.split("url(").skip(1).all(own)
    };
    if svg.len() > MOST_PICTURE {
        return false;
    }
    let Ok(all) = roxmltree::Document::parse(svg) else {
        return false;
    };
    all.root_element()
        .has_tag_name(("http://www.w3.org/2000/svg", "svg"))
        && all.descendants().all(|n| {
            let name = n.tag_name().name().to_ascii_lowercase();
            !(n.is_pi() || matches!(name.as_str(), "script" | "foreignobject" | "iframe"))
                && (name != "style" || styled(n.text().unwrap_or("")))
                && n.attributes().all(|a| {
                    let name = a.name().to_ascii_lowercase();
                    !name.starts_with("on")
                        && if name == "href" {
                            own(a.value())
                        } else {
                            styled(a.value())
                        }
                })
        })
}

/// `words` as part of a file's name: `Ages by sex` is `ages-by-sex`.
fn slug(words: &str, most: usize) -> String {
    let mut out = String::new();
    let plain = words.nfd().filter(|c| !is_combining_mark(*c));
    for c in plain.flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= most {
            break;
        }
    }
    out.trim_end_matches('-').to_string()
}

/// `base`, or the first of `base-2`, `base-3` that is not `taken`.
fn free(base: &str, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// The figures the document took, by file, such as `tally/survey.json`. Any
/// other JSON there is the person's own.
fn own_files(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.join(FOLDER)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") && !name.starts_with('.'))
        .map(|name| format!("{FOLDER}/{name}"))
        .filter(|file| is_figures(root, file))
        .collect();
    out.sort();
    out
}

/// Whether `file` in the document is figures from Tally, which start with
/// saying so. The Data dialog leaves those to this one.
pub(crate) fn is_figures(root: &Path, file: &str) -> bool {
    let mut start = [0; 64];
    file.starts_with("tally/")
        && fs::File::open(root.join(file)).is_ok_and(|mut f| {
            let n = f.read(&mut start).unwrap_or(0);
            let start = String::from_utf8_lossy(&start[..n]);
            let start: String = start.split_whitespace().collect();
            start.starts_with(&format!("{{\"format\":\"{FORMAT}\""))
        })
}

/// `file` as the page names it, when it can be one of [`own_files`].
fn own_path(root: &Path, file: &str) -> Result<PathBuf, String> {
    let name = file
        .strip_prefix("tally/")
        .filter(|n| n.ends_with(".json"))
        .ok_or("Those are not figures from Tally.")?;
    Ok(root.join(FOLDER).join(crate::files::plain_name(name)?))
}

fn read_own(root: &Path, file: &str) -> Result<Figures, String> {
    let path = own_path(root, file)?;
    if quoin_compile::leads_away(root, &path) {
        return Err(format!(
            "{file} cannot be read: {}.",
            quoin_compile::PRIVATE
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("{file} cannot be read: {}", words(e)))?;
    parse(&bytes, file)
}

/// The figures the document has in `file`; none when it has yet to take any.
fn taken(root: &Path, file: &str) -> Result<Option<Figures>, String> {
    match own_path(root, file)?.exists() {
        true => read_own(root, file).map(Some),
        false => Ok(None),
    }
}

// Where the projects are -------------------------------------------------

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Links {
    /// The way from the document's folder to the project each file of
    /// figures came from.
    #[serde(default)]
    projects: BTreeMap<String, String>,
}

fn read_links(root: &Path) -> Links {
    // A damaged one costs a "Find it", and is written again then.
    quoin_compile::read_bytes(root, LINKS)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The way from `root` to `to`, with forward slashes. Nothing when it is
/// not in the folder `root` is in.
fn way_to(root: &Path, to: &Path) -> Option<String> {
    let (root, to) = (fs::canonicalize(root).ok()?, fs::canonicalize(to).ok()?);
    let (from, to): (Vec<_>, Vec<_>) = (root.components().collect(), to.components().collect());
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let normal = |c: &Component| matches!(c, Component::Normal(_));
    if same == 0 || from.len() - same > 1 || !from[same..].iter().chain(&to[same..]).all(normal) {
        return None;
    }
    let up = from[same..].iter().map(|_| "..".to_string());
    let down = to[same..]
        .iter()
        .map(|c| c.as_os_str().to_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

/// Where `way` leads from `root`. The document says it, so it may only be
/// steps up and down on the same drive, to a file Tally writes: never a
/// drive, another computer, or a name Windows reads as something else.
fn follow(root: &Path, way: &str) -> Option<PathBuf> {
    let mut at = fs::canonicalize(root).ok()?;
    for step in way.split('/') {
        match step {
            ".." if at.pop() => {}
            "" | "." | ".." => return None,
            _ if step.contains(['\\', ':', '\0']) => return None,
            step => at.push(step),
        }
    }
    EXTENSIONS
        .iter()
        .any(|e| has_extension(&at, e))
        .then_some(at)
}

/// Where this computer has each project, by the document's file of figures.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Places {
    projects: BTreeMap<String, PathBuf>,
}

/// What the shell remembers about projects, managed by Tauri.
#[derive(Default)]
pub struct Tally {
    places: Mutex<Places>,
    /// Projects chosen and not used yet, since Quoin started.
    chosen: Mutex<BTreeMap<String, PathBuf>>,
    /// What the newest acceptance in each document wrote over.
    before: Mutex<HashMap<PathBuf, Written>>,
    /// Held while a document's figures are read and written again.
    writing: Mutex<()>,
}

fn places_file<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("tally-projects.json"))
}

fn place_key(root: &Path, file: &str) -> String {
    root.join(file).to_string_lossy().into_owned()
}

impl Tally {
    pub fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        let places = places_file(app)
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            places: Mutex::new(places),
            ..Self::default()
        }
    }

    /// Waits until nothing else is writing figures.
    fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Where the project behind `file` is, when it is still there.
    fn find(&self, root: &Path, file: &str) -> Option<PathBuf> {
        let key = place_key(root, file);
        let chosen = self.chosen.lock().ok()?.get(&key).cloned();
        let placed = self.places.lock().ok()?.projects.get(&key).cloned();
        chosen
            .into_iter()
            .chain(placed)
            .find(|p| p.is_file())
            .or_else(|| {
                let links = read_links(root);
                let way = links.projects.get(file)?;
                follow(root, way).filter(|p| p.is_file())
            })
    }

    fn choose(&self, root: &Path, file: &str, path: &Path) {
        if let Ok(mut chosen) = self.chosen.lock() {
            chosen.insert(place_key(root, file), path.to_path_buf());
        }
    }

    /// Projects chosen for this document that it has nothing from yet.
    fn waiting(&self, root: &Path) -> Vec<String> {
        let folder = root.join(FOLDER);
        let chosen = self.chosen.lock().unwrap_or_else(|p| p.into_inner());
        chosen
            .keys()
            .filter_map(|key| Path::new(key).strip_prefix(&folder).ok())
            .map(|name| format!("{FOLDER}/{}", name.to_string_lossy()))
            .filter(|file| !root.join(file).exists())
            .collect()
    }

    /// Remembers that `file` has figures from the project at `path`: here,
    /// and in the document when a way leads there from its folder.
    fn remember(&self, root: &Path, file: &str, path: &Path, places_at: Option<&Path>) {
        let mut places = self.places.lock().unwrap_or_else(|p| p.into_inner());
        let key = place_key(root, file);
        if places.projects.get(&key).map(PathBuf::as_path) != Some(path) {
            places.projects.insert(key, path.to_path_buf());
            if let Some(at) = places_at
                && let Ok(json) = serde_json::to_vec_pretty(&*places)
                && let Err(e) = write_atomic(at, &json)
            {
                eprintln!("quoin: could not note where a Tally project is: {e}");
            }
        }
        drop(places);
        let mut links = read_links(root);
        let was = links.clone();
        match way_to(root, path) {
            Some(way) => links.projects.insert(file.to_string(), way),
            // An old way would lead to the wrong project.
            None => links.projects.remove(file),
        };
        // This computer remembers it all the same if the document cannot.
        if links != was
            && let Ok(json) = serde_json::to_string_pretty(&links)
        {
            let _ = write_atomic(&root.join(LINKS), (json + "\n").as_bytes());
        }
    }
}

/// The document's file for the figures of the project at `path`: the one it
/// has them in already, or a new one named after the project.
fn file_for(tally: &Tally, root: &Path, path: &Path, project: &Figures) -> String {
    let same = |a: &Path| {
        a == path
            || fs::canonicalize(a)
                .ok()
                .zip(fs::canonicalize(path).ok())
                .is_some_and(|(a, b)| a == b)
    };
    let own = own_files(root);
    let waiting = tally.waiting(root);
    if let Some(file) = own
        .iter()
        .chain(&waiting)
        .find(|f| tally.find(root, f).is_some_and(|p| same(&p)))
    {
        return file.clone();
    }
    // Ids are made at random, so a shared one is the same analysis, in a
    // project that was moved or saved under another name.
    if let Some(file) = own.iter().find(|f| {
        read_own(root, f).is_ok_and(|o| o.results.keys().any(|id| project.results.contains_key(id)))
    }) {
        return file.clone();
    }
    let name = match project.name.trim() {
        "" => path.file_stem().unwrap_or_default().to_string_lossy(),
        name => name.into(),
    };
    let mut base = slug(&name, 40);
    // Names Windows keeps for itself.
    let kept = matches!(base.as_str(), "con" | "prn" | "aux" | "nul")
        || base.len() == 4 && (base.starts_with("com") || base.starts_with("lpt"));
    if base.is_empty() || kept {
        base = format!("figures{}{base}", if kept { "-" } else { "" });
    }
    let file = |name: &str| format!("{FOLDER}/{name}.json");
    file(&free(&base, |name| {
        root.join(file(name)).exists() || waiting.contains(&file(name))
    }))
}

// Taking figures into the document ---------------------------------------

/// Files to write in the document's folder, by path; nothing for one to
/// take away.
type Files = Vec<(String, Option<Vec<u8>>)>;

/// What was written, and what each file held before.
#[derive(Debug, Default)]
struct Written {
    now: Files,
    before: Files,
}

/// Writes `files`, all of them or none. A file that is as it should be is
/// left alone.
fn write_files(root: &Path, files: Files) -> Result<Written, String> {
    crate::words::there(root).map_err(words)?;
    if fs::symlink_metadata(root.join(FOLDER)).is_ok_and(|m| m.is_symlink()) {
        return Err(format!(
            "The folder {FOLDER} in this document is a link to somewhere else, so Quoin does not write in it."
        ));
    }
    let put = |file: &str, bytes: &Option<Vec<u8>>| match bytes {
        Some(bytes) => write_atomic(&root.join(file), bytes),
        None => fs::remove_file(root.join(file)).or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        }),
    };
    let mut done = Written::default();
    for (file, bytes) in files {
        let before = quoin_compile::read_bytes(root, &file).ok();
        if before == bytes {
            continue;
        }
        if let Err(e) = put(&file, &bytes) {
            for (file, bytes) in &done.before {
                let _ = put(file, bytes);
            }
            return Err(format!("{file} could not be written: {}", words(e)));
        }
        done.before.push((file.clone(), before));
        done.now.push((file, bytes));
    }
    Ok(done)
}

/// The file of a chart's picture, from the document's folder.
fn picture_of(chart: &Value) -> Option<String> {
    let name = text(chart, "picture");
    let plain = name.ends_with(".svg") && crate::files::plain_name(name).is_ok();
    plain.then(|| format!("{FOLDER}/{name}"))
}

fn charts(result: &Value) -> impl Iterator<Item = (&String, &Value)> {
    entries(result, "charts")
}

/// The figures of `project` whose ids are in `ids`, put into those the
/// document has in `file`: the files to write. Its charts become pictures
/// beside it, each keeping its name from one run to the next, since the
/// page asks for it by that.
fn take(own: Option<&Figures>, project: &Figures, file: &str, ids: &[String]) -> Files {
    let base = file
        .trim_start_matches("tally/")
        .trim_end_matches(".json")
        .to_string();
    let mut files: Files = Vec::new();
    let mut results = own.map(|o| o.results.clone()).unwrap_or_default();
    for id in ids {
        let Some(new) = project.results.get(id) else {
            continue;
        };
        let old = results.get(id).cloned().unwrap_or_default();
        let had: BTreeMap<&String, String> = charts(&old)
            .filter_map(|(title, c)| Some((title, picture_of(c)?)))
            .collect();
        let mut used: Vec<String> = had.values().cloned().collect();
        let mut new = new.clone();
        let mut drawn: Vec<String> = Vec::new();
        if let Some(Value::Object(all)) = new.get_mut("charts") {
            for (title, chart) in all.iter_mut() {
                let Value::Object(chart) = chart else {
                    continue;
                };
                let svg = chart.remove("svg");
                chart.remove("picture");
                let Some(Value::String(svg)) = svg.filter(|s| s.as_str().is_some_and(is_drawing))
                else {
                    continue;
                };
                let name = had.get(title).cloned().unwrap_or_else(|| {
                    let words = [base.as_str(), &id[..id.len().min(6)], &slug(title, 40)].join("-");
                    let path = |name: &str| format!("{FOLDER}/{name}.svg");
                    path(&free(words.trim_end_matches('-'), |n| {
                        used.contains(&path(n))
                    }))
                });
                used.push(name.clone());
                drawn.push(name.clone());
                chart.insert(
                    "picture".into(),
                    name.trim_start_matches("tally/").to_string().into(),
                );
                files.push((name, Some(svg.into_bytes())));
            }
        }
        // A chart that is not drawn any more must not stay on the page as
        // if it were new.
        let gone = had.into_values().filter(|p| !drawn.contains(p));
        files.extend(gone.map(|p| (p, None)));
        if let Value::Object(new) = &mut new {
            new.insert("engine".into(), project.engine.clone().into());
            new.insert("saved_at".into(), project.saved_at.clone().into());
        }
        results.insert(id.clone(), new);
    }
    let all = serde_json::json!({
        "format": FORMAT,
        "version": VERSION,
        "name": project.name,
        "results": results,
    });
    // The pictures come first: the page is drawn again after any of these.
    files.push((file.to_string(), Some(format!("{all:#}\n").into_bytes())));
    files
}

// What the interface shows ------------------------------------------------

/// How a result was made, in what a person can read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    /// When the analysis was run.
    pub at: String,
    /// Its weight, filter, split and base, in a sentence.
    pub how: String,
}

fn made(result: &Value) -> Made {
    let made = result.get("made").unwrap_or(&Value::Null);
    Made {
        at: text(made, "at").to_string(),
        how: text(made, "in_words").to_string(),
    }
}

/// One analysis, for choosing from a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    pub title: String,
    /// What tells it from others of the same title: its first table.
    pub about: String,
    pub made: Made,
    /// Why Tally says it is out of date.
    pub out_of_date: Option<String>,
    /// The document has it already.
    pub taken: bool,
    /// Tally has it from a later run than the document does.
    pub newer: bool,
}

/// A project the document can take figures from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// The document's own file of its figures.
    pub file: String,
    pub name: String,
    /// The project's file is where it was.
    pub found: bool,
    /// Why it could not be read.
    pub problem: Option<String>,
    pub results: Vec<Listed>,
}

fn out_of_date(result: &Value) -> Option<String> {
    Some(text(result, "out_of_date").to_string()).filter(|s| !s.is_empty())
}

fn listed(id: &str, own: Option<&Value>, new: Option<&Value>) -> Option<Listed> {
    let shown = own.or(new)?;
    Some(Listed {
        id: id.to_string(),
        title: text(shown, "title").to_string(),
        about: entries(shown, "tables")
            .chain(entries(shown, "charts"))
            .map(|(name, _)| name.clone())
            .next()
            .unwrap_or_default(),
        made: made(shown),
        // What Tally says of the run the document has, if it is still that one.
        out_of_date: out_of_date(new.unwrap_or(shown)),
        taken: own.is_some(),
        newer: own.zip(new).is_some_and(|(o, n)| made(o).at != made(n).at),
    })
}

fn project(tally: &Tally, root: &Path, file: &str) -> Project {
    let mut out = Project {
        file: file.to_string(),
        ..Project::default()
    };
    let own = taken(root, file).unwrap_or_else(|e| {
        out.problem = Some(e);
        None
    });
    let path = tally.find(root, file);
    out.found = path.is_some();
    let new = path.and_then(|p| {
        read_project(&p)
            .map_err(|e| out.problem.get_or_insert(e))
            .ok()
    });
    let either = new.as_ref().or(own.as_ref());
    out.name = either.map(|f| f.name.clone()).unwrap_or_default();
    let old = |id: &str| own.as_ref().and_then(|o| o.results.get(id));
    for (id, result) in new.iter().flat_map(|n| &n.results) {
        out.results.extend(listed(id, old(id), Some(result)));
    }
    for (id, result) in own.iter().flat_map(|o| &o.results) {
        if !out.results.iter().any(|r| r.id == *id) {
            out.results.extend(listed(id, Some(result), None));
        }
    }
    out
}

fn projects(tally: &Tally, root: &Path) -> Vec<Project> {
    own_files(root)
        .into_iter()
        .chain(tally.waiting(root))
        .map(|file| project(tally, root, &file))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub text: String,
    /// The page can ask for it by name.
    pub named: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Table {
    /// Its name in the figures.
    pub name: String,
    pub title: String,
    pub headings: Vec<String>,
    /// The name of each column's figures, for one that has them.
    pub columns: Vec<Option<String>>,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub name: Option<String>,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chart {
    pub name: String,
    pub title: String,
    pub headline: String,
    pub description: String,
    /// Its picture as SVG, when it has one Quoin can use.
    pub svg: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sentence {
    pub name: String,
    pub text: String,
}

/// One analysis with all that can be taken from it: as the document has it,
/// or as Tally does when the document does not have it yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub listed: Listed,
    pub sentences: Vec<Sentence>,
    pub tables: Vec<Table>,
    pub charts: Vec<Chart>,
}

fn strings(value: Option<&Value>) -> Vec<String> {
    let items = value.and_then(Value::as_array).into_iter().flatten();
    items
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect()
}

fn names(value: Option<&Value>) -> Vec<Option<String>> {
    let items = value.and_then(Value::as_array).into_iter().flatten();
    items.map(|v| v.as_str().map(str::to_string)).collect()
}

/// Whether the page stops at `text` as an empty value: `_blank` in
/// quoin-data.typ.
fn is_blank(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    ["", "na", "n/a", "nan", "null", "-", ".", ".."].contains(&text.as_str())
}

fn table(name: &str, table: &Value) -> Table {
    let print: Vec<Vec<String>> = table
        .get("print")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(|r| strings(Some(r))).collect())
        .unwrap_or_default();
    let mut print = print.into_iter();
    let headings = print.next().unwrap_or_default();
    let columns = names(table.get("columns"));
    let named = names(table.get("rows"));
    let rows = print
        .enumerate()
        .map(|(i, cells)| {
            let row = named.get(i).cloned().flatten();
            let figures = row
                .as_ref()
                .and_then(|r| table.get("cells")?.get(r)?.as_object());
            Row {
                cells: cells
                    .into_iter()
                    .enumerate()
                    .map(|(j, text)| Cell {
                        named: columns
                            .get(j)
                            .and_then(Option::as_ref)
                            .and_then(|c| figures?.get(c)?.as_str())
                            .is_some_and(|t| !is_blank(t)),
                        text,
                    })
                    .collect(),
                name: row,
            }
        })
        .collect();
    Table {
        name: name.to_string(),
        title: text(table, "title").to_string(),
        headings,
        columns,
        rows,
        notes: strings(table.get("notes")),
    }
}

fn entries<'a>(result: &'a Value, key: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    result
        .get(key)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}

fn shown(tally: &Tally, root: &Path, file: &str, id: &str) -> Result<Shown, String> {
    let own = taken(root, file)?;
    let own = own.as_ref().and_then(|o| o.results.get(id));
    let new = match tally.find(root, file) {
        Some(path) => read_project(&path).map(Some).or_else(|e| match own {
            // The document's own copy is enough to show.
            Some(_) => Ok(None),
            None => Err(e),
        })?,
        None => None,
    };
    let new = new.as_ref().and_then(|n| n.results.get(id));
    let listed = listed(id, own, new).ok_or("That analysis is not in the project any more.")?;
    let result = own.or(new).unwrap_or(&Value::Null);
    let svg = |chart: &Value| match own {
        Some(_) => quoin_compile::read_text(root, &picture_of(chart)?).ok(),
        None => chart.get("svg")?.as_str().map(str::to_string),
    };
    Ok(Shown {
        listed,
        sentences: entries(result, "sentences")
            .map(|(name, text)| Sentence {
                name: name.clone(),
                text: text.as_str().unwrap_or("").to_string(),
            })
            .filter(|s| !is_blank(&s.text))
            .collect(),
        tables: entries(result, "tables")
            .map(|(name, t)| table(name, t))
            .collect(),
        charts: entries(result, "charts")
            .map(|(name, c)| Chart {
                name: name.clone(),
                title: text(c, "title").to_string(),
                headline: text(c, "headline").to_string(),
                description: text(c, "description").to_string(),
                svg: svg(c).filter(|s| is_drawing(s)),
            })
            .collect(),
    })
}

// Newer figures ------------------------------------------------------------

/// A figure on the page by what it shows, to find it again after more
/// writing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Figure {
    /// The document's file of figures, or of the picture.
    from: String,
    id: String,
    /// The way to it in the result.
    at: Vec<String>,
    /// How many of the same come before it.
    nth: usize,
}

/// One figure of Tally's in the document.
#[derive(Debug, Clone, PartialEq)]
struct Use {
    figure: Figure,
    place: Place,
    around: (String, String),
}

/// Where something is in the writing, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Place {
    pub file: String,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Number,
    Table,
    Chart,
}

/// A figure on the page that reads differently in Tally now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: Kind,
    /// What it is of: the row and column of a number, or a title.
    pub name: String,
    pub before: String,
    /// Nothing when Tally does not have it any more.
    pub after: Option<String>,
    /// How many cells of a table differ, when it is still the same shape.
    pub cells: Option<usize>,
    /// The words on each side of a number in the text.
    pub around: (String, String),
    pub place: Place,
    pub figure: Figure,
    /// The document's copy had lost it, and Tally has it again.
    pub back: bool,
}

/// An analysis the document has and Tally has run again, or lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Newer {
    pub id: String,
    pub title: String,
    pub before: Made,
    /// Nothing when it is not in the project's Report any more.
    pub after: Option<Made>,
    /// The data in the project is not what the document's figures are from.
    pub data: bool,
    /// Other variables or options were chosen for it.
    pub choices: bool,
    pub out_of_date: Option<String>,
    /// What changes on the page; empty when it says the same as before.
    pub changes: Vec<Change>,
}

/// What Tally has for the document from one project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    pub file: String,
    pub name: String,
    pub found: bool,
    pub problem: Option<String>,
    /// To take these figures and not some saved since.
    pub stamp: String,
    pub results: Vec<Newer>,
}

/// Every figure of Tally's in the writing, in the order it prints.
fn uses(open: &mut Open) -> Vec<Use> {
    let writing = crate::search::writing(open);
    let mut out = Vec::new();
    for file in writing {
        let Some(doc) = open.editors.get(&file).map(EditorDoc::document) else {
            continue;
        };
        let place = |range: &Range<usize>| Place {
            file: file.clone(),
            from: range.start,
            to: range.end,
        };
        let mut found: Vec<Use> = Vec::new();
        for used in doc.data_uses() {
            let Some(
                DataItem::Value { file: from, at, .. }
                | DataItem::Cell { file: from, at, .. }
                | DataItem::Each { file: from, at, .. }
                | DataItem::Table { file: from, at, .. }
                | DataItem::Chart { file: from, at, .. },
            ) = used.item
            else {
                continue;
            };
            let [results, id, at @ ..] = at.as_slice() else {
                continue;
            };
            if results == "results" && from.starts_with("tally/") {
                let around = doc.in_context(std::slice::from_ref(&used.range)).pop();
                let (before, _, after) = around.unwrap_or_default();
                found.push(Use {
                    figure: Figure {
                        from,
                        id: id.clone(),
                        at: at.to_vec(),
                        nth: 0,
                    },
                    place: place(&used.range),
                    around: crate::search::nearest(&before, &after),
                });
            }
        }
        // A picture whose words for blind readers the writer typed.
        for used in doc.picture_uses() {
            let Some(path) = crate::zotero::from_root(&file, &used.path) else {
                continue;
            };
            if path.starts_with("tally/") {
                found.push(Use {
                    figure: Figure {
                        from: path,
                        ..Figure::default()
                    },
                    place: place(&used.range),
                    around: Default::default(),
                });
            }
        }
        found.sort_by_key(|u| u.place.from);
        out.extend(found);
    }
    let mut seen: HashMap<Figure, usize> = HashMap::new();
    for used in &mut out {
        let nth = seen.entry(used.figure.clone()).or_default();
        used.figure.nth = *nth;
        *nth += 1;
    }
    out
}

fn walk<'a>(result: &'a Value, at: &[String]) -> Option<&'a Value> {
    at.iter().try_fold(result, |v, step| v.get(step))
}

/// What a scalar or a list of rows says, to hold against another.
fn said(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// Which chart of `result` a use of it shows, by name.
fn chart_at<'a>(result: &'a Value, used: &Use) -> Option<&'a String> {
    charts(result)
        .find(|(name, chart)| match used.figure.at.as_slice() {
            [] => picture_of(chart).as_ref() == Some(&used.figure.from),
            [charts, title, last] => charts == "charts" && last == "description" && title == *name,
            _ => false,
        })
        .map(|(name, _)| name)
}

/// What becomes of `used` when `old`, the result the document has, gives
/// way to `new`. Nothing when it reads the same.
fn change(root: &Path, used: &Use, old: &Value, new: &Value) -> Option<Change> {
    let one = |kind, name: String, before: String, after: Option<String>| Change {
        kind,
        name,
        before,
        after,
        cells: None,
        around: used.around.clone(),
        place: used.place.clone(),
        figure: used.figure.clone(),
        back: false,
    };
    let at = used.figure.at.as_slice();
    if let Some(name) = chart_at(old, used) {
        let before = &old["charts"][name];
        let after = new.get("charts").and_then(|c| c.get(name));
        let svg = after
            .and_then(|c| c.get("svg")?.as_str())
            .filter(|s| is_drawing(s));
        let drawn = picture_of(before).and_then(|p| quoin_compile::read_text(root, &p).ok());
        let words = |c: &Value| text(c, "description").to_string();
        let same = drawn.as_deref() == svg && after.map(words) == Some(words(before));
        return (!same || svg.is_none()).then(|| {
            one(
                Kind::Chart,
                text(before, "title").to_string(),
                words(before),
                after.filter(|_| svg.is_some()).map(words),
            )
        });
    }
    let name = match at {
        [tables, _, cells, row, column] if tables == "tables" && cells == "cells" => {
            format!("{row}: {column}")
        }
        [tables, title, print] if tables == "tables" && print == "print" => title.clone(),
        [charts, title, _] if charts == "charts" => title.clone(),
        [.., last] => last.clone(),
        [] => return None,
    };
    let after = walk(new, at);
    let Some(before) = walk(old, at) else {
        // The writer took figures without it, and it is there again.
        let kind = match after? {
            Value::Array(_) => Kind::Table,
            _ if at[0] == "charts" => Kind::Chart,
            _ => Kind::Number,
        };
        let now = after.filter(|_| kind != Kind::Table).map(said);
        return Some(Change {
            back: true,
            ..one(kind, name, String::new(), now.or(Some(String::new())))
        });
    };
    if after == Some(before) {
        return None;
    }
    let rows = |v: &Value| -> Option<Vec<Vec<String>>> {
        let rows = v.as_array()?.iter();
        rows.map(|r| r.as_array().map(|_| strings(Some(r))))
            .collect()
    };
    if let Some(cells) = rows(before) {
        let mut out = one(Kind::Table, name, String::new(), after.map(said));
        out.after = after.map(|_| String::new());
        out.cells = after.and_then(rows).and_then(|new| {
            let shape = |t: &[Vec<String>]| t.iter().map(Vec::len).collect::<Vec<_>>();
            let differ = |(a, b): (&String, &String)| a != b;
            (shape(&cells) == shape(&new)).then(|| {
                let (a, b) = (cells.iter().flatten(), new.iter().flatten());
                a.zip(b).filter(|p| differ(*p)).count()
            })
        });
        return Some(out);
    }
    Some(one(Kind::Number, name, said(before), after.map(said)))
}

/// What is newer in the project `new` for the figures `own` the document
/// has, `uses` being where it uses them.
fn newer(root: &Path, own: &Figures, new: &Figures, uses: &[Use]) -> Vec<Newer> {
    let hash = |r: &Value| {
        let made = r.get("made")?;
        Some(text(made, "data").to_string()).filter(|s| !s.is_empty())
    };
    let choices = |r: &Value| r.get("made").and_then(|m| m.get("choices")).cloned();
    own.results
        .iter()
        .filter_map(|(id, old)| {
            let mine = uses.iter().filter(|u| {
                u.figure.id == *id || u.figure.id.is_empty() && chart_at(old, u).is_some()
            });
            let Some(now) = new.results.get(id) else {
                // One nothing on the page is from is no loss.
                mine.clone().next()?;
                return Some(Newer {
                    id: id.clone(),
                    title: text(old, "title").to_string(),
                    before: made(old),
                    after: None,
                    data: false,
                    choices: false,
                    out_of_date: None,
                    changes: Vec::new(),
                });
            };
            let mut changes: Vec<Change> = Vec::new();
            for change in mine.filter_map(|u| change(root, u, old, now)) {
                // A chart is there twice: its picture, and the words for it.
                let twice = changes.iter().any(|c| {
                    c.kind == Kind::Chart
                        && change.kind == Kind::Chart
                        && c.place.file == change.place.file
                        && c.place.from <= change.place.from
                        && change.place.to <= c.place.to
                });
                if !twice {
                    changes.push(change);
                }
            }
            let again = made(old).at != made(now).at || text(old, "mark") != text(now, "mark");
            (again || !changes.is_empty()).then(|| Newer {
                id: id.clone(),
                title: text(now, "title").to_string(),
                before: made(old),
                after: Some(made(now)),
                data: hash(old).zip(hash(now)).is_some_and(|(a, b)| a != b),
                choices: choices(old) != choices(now),
                out_of_date: out_of_date(now),
                changes,
            })
        })
        .collect()
}

/// What each project has now for a document that uses `uses`.
fn news(tally: &Tally, root: &Path, uses: &[Use]) -> Vec<News> {
    own_files(root)
        .into_iter()
        .map(|file| {
            let mut out = News {
                file: file.clone(),
                ..News::default()
            };
            let own = match read_own(root, &file) {
                Ok(own) => own,
                Err(e) => {
                    out.problem = Some(e);
                    return out;
                }
            };
            out.name = own.name.clone();
            let Some(path) = tally.find(root, &file) else {
                return out;
            };
            out.found = true;
            match read_project(&path) {
                Ok(new) => {
                    out.results = newer(root, &own, &new, uses);
                    out.stamp = new.stamp;
                }
                Err(e) => out.problem = Some(e),
            }
            out
        })
        .collect()
}

/// Newer figures the writer takes: the analyses `ids` of the document's
/// `file`. `stamp` is that of the news they were shown in.
#[derive(Debug, Clone, Deserialize)]
pub struct Accepted {
    file: String,
    ids: Vec<String>,
    stamp: String,
}

/// Takes them all or none.
fn accept(tally: &Tally, root: &Path, chosen: &[Accepted]) -> Result<Written, String> {
    let mut files = Files::new();
    for Accepted { file, ids, stamp } in chosen {
        let path = tally
            .find(root, file)
            .ok_or("The Tally project is not where it was.")?;
        let new = read_project(&path)?;
        if new.stamp != *stamp {
            return Err("The project was saved in Tally again while this was open. Look at the figures once more.".into());
        }
        let own = read_own(root, file)?;
        files.extend(take(Some(&own), &new, file, ids));
    }
    write_files(root, files)
}

/// Puts back what the last acceptance wrote over, unless something else has
/// changed those files since.
fn put_back(tally: &Tally, root: &Path) -> Result<(), String> {
    let mut all = tally.before.lock().map_err(|e| e.to_string())?;
    let last = all.get(root).ok_or("There is nothing to put back.")?;
    let same = |(file, bytes): &(String, Option<Vec<u8>>)| fs::read(root.join(file)).ok() == *bytes;
    if !last.now.iter().all(same) {
        return Err("The figures have changed again since, so they stay as they are.".into());
    }
    write_files(root, last.before.clone())?;
    // Kept until now, so that a full disk is no end to it.
    all.remove(root);
    Ok(())
}

/// What a command works with.
struct Desk<'a> {
    tally: &'a Tally,
    open: &'a Mutex<Open>,
    /// The document's folder.
    root: &'a Path,
    /// Where this computer remembers the projects.
    places: Option<PathBuf>,
}

impl Desk<'_> {
    fn uses(&self) -> Result<Vec<Use>, String> {
        // A document with none need not be gone through.
        if own_files(self.root).is_empty() {
            return Ok(Vec::new());
        }
        Ok(uses(&mut *self.open.lock().map_err(|e| e.to_string())?))
    }

    /// The page reads the figures again.
    fn refresh(&self) -> Result<(), String> {
        let mut open = self.open.lock().map_err(|e| e.to_string())?;
        open.compiler.refresh();
        Ok(())
    }
}

/// Runs `job` for the window's document, off the window's own thread. It
/// holds the document only for as long as it reads the writing: typing waits
/// for that, and a project may be large or on a slow drive.
async fn at_desk<R: Runtime, T: Send + 'static>(
    window: &WebviewWindow<R>,
    job: impl FnOnce(&Desk) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let open = window.state::<Documents>().get(window.label())?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = open
            .lock()
            .map_err(|e| e.to_string())?
            .location
            .root
            .clone();
        job(&Desk {
            tally: &app.state::<Tally>(),
            open: &open,
            root: &root,
            places: places_file(&app),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The projects this document has figures from, and any chosen since.
#[tauri::command]
pub async fn tally_projects<R: Runtime>(window: WebviewWindow<R>) -> Result<Vec<Project>, String> {
    at_desk(&window, |desk| Ok(projects(desk.tally, desk.root))).await
}

/// Asks for a Tally project. `file` is for one that has moved: the figures
/// in the document it should hold. Nothing if the person cancelled.
#[tauri::command]
pub async fn tally_choose<R: Runtime>(
    window: WebviewWindow<R>,
    file: Option<String>,
) -> Result<Option<Project>, String> {
    let picked = dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        "Choose a Tally project",
        |dialog| dialog.add_filter("Tally project, or figures from one", &EXTENSIONS),
    )
    .await;
    let Some(path) = picked else {
        return Ok(None);
    };
    at_desk(&window, move |desk| {
        let places = desk.places.as_deref();
        choose(desk.tally, desk.root, &path, file.as_deref(), places).map(Some)
    })
    .await
}

fn choose(
    tally: &Tally,
    root: &Path,
    path: &Path,
    file: Option<&str>,
    places: Option<&Path>,
) -> Result<Project, String> {
    let new = read_project(path)?;
    let file = match file {
        Some(file) => {
            let own = read_own(root, file)?;
            if !own.results.keys().any(|id| new.results.contains_key(id)) {
                return Err(format!(
                    "None of the analyses this document has from {} are in {}. Choose the project they came from.",
                    own.name,
                    file_name(path)
                ));
            }
            tally.remember(root, file, path, places);
            file.to_string()
        }
        None if new.results.is_empty() => {
            return Err(format!(
                "There are no results in {} yet. Run an analysis in Tally and save the project.",
                file_name(path)
            ));
        }
        None => file_for(tally, root, path, &new),
    };
    tally.choose(root, &file, path);
    Ok(project(tally, root, &file))
}

/// One analysis, with everything that can be taken from it.
#[tauri::command]
pub async fn tally_result<R: Runtime>(
    window: WebviewWindow<R>,
    file: String,
    id: String,
) -> Result<Shown, String> {
    at_desk(&window, move |desk| {
        shown(desk.tally, desk.root, &file, &id)
    })
    .await
}

/// Copies an analysis into the document, unless it has it, and answers the
/// picture of each of its charts, by the chart's name.
#[tauri::command]
pub async fn tally_take<R: Runtime>(
    window: WebviewWindow<R>,
    file: String,
    id: String,
) -> Result<BTreeMap<String, String>, String> {
    at_desk(&window, move |desk| {
        let _one = desk.tally.one_at_a_time();
        let pictures = bring(desk.tally, desk.root, &file, &id, desk.places.as_deref())?;
        desk.refresh()?;
        Ok(pictures)
    })
    .await
}

fn bring(
    tally: &Tally,
    root: &Path,
    file: &str,
    id: &str,
    places: Option<&Path>,
) -> Result<BTreeMap<String, String>, String> {
    let mut own = taken(root, file)?;
    if own.as_ref().is_none_or(|o| !o.results.contains_key(id)) {
        let path = tally
            .find(root, file)
            .ok_or("The Tally project is not where it was.")?;
        let new = read_project(&path)?;
        if !new.results.contains_key(id) {
            return Err("That analysis is not in the project any more.".into());
        }
        write_files(root, take(own.as_ref(), &new, file, &[id.to_string()]))?;
        tally.remember(root, file, &path, places);
        own = taken(root, file)?;
    }
    let result = own.and_then(|o| o.results.get(id).cloned());
    Ok(charts(&result.unwrap_or_default())
        .filter_map(|(name, c)| Some((name.clone(), picture_of(c)?)))
        .collect())
}

/// What Tally has that is newer than the figures in the document.
#[tauri::command]
pub async fn tally_news<R: Runtime>(window: WebviewWindow<R>) -> Result<Vec<News>, String> {
    at_desk(&window, |desk| {
        let uses = desk.uses()?;
        Ok(news(desk.tally, desk.root, &uses))
    })
    .await
}

/// Where a figure is in the writing now; nothing once it is taken out.
#[tauri::command]
pub async fn tally_where<R: Runtime>(
    window: WebviewWindow<R>,
    figure: Figure,
) -> Result<Option<Place>, String> {
    at_desk(&window, move |desk| {
        let uses = desk.uses()?;
        let found = uses.into_iter().find(|u| u.figure == figure);
        Ok(found.map(|u| u.place))
    })
    .await
}

/// Takes newer figures into the document.
#[tauri::command]
pub async fn tally_accept<R: Runtime>(
    window: WebviewWindow<R>,
    chosen: Vec<Accepted>,
) -> Result<(), String> {
    at_desk(&window, move |desk| {
        let Desk { tally, root, .. } = *desk;
        let _one = tally.one_at_a_time();
        let done = accept(tally, root, &chosen)?;
        for Accepted { file, .. } in &chosen {
            if let Some(path) = tally.find(root, file) {
                tally.remember(root, file, &path, desk.places.as_deref());
            }
        }
        tally
            .before
            .lock()
            .map_err(|e| e.to_string())?
            .insert(root.to_path_buf(), done);
        desk.refresh()
    })
    .await
}

/// Goes back to the figures from before the last ones taken.
#[tauri::command]
pub async fn tally_put_back<R: Runtime>(window: WebviewWindow<R>) -> Result<(), String> {
    at_desk(&window, |desk| {
        let _one = desk.tally.one_at_a_time();
        put_back(desk.tally, desk.root)?;
        desk.refresh()
    })
    .await
}

#[cfg(test)]
mod tests;
