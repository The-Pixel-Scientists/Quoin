// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a new document starts from (issue #42): a few starters that ship
//! with Quoin, and the person's own templates, which are document folders
//! kept in `<config>/templates/<id>/`.
//!
//! A shipped starter is a `main.typ` and, but for the plain one, a template
//! package in `template/` (issue #30, docs/TEMPLATES.md): `typst.toml` names
//! its slots, `look.toml` holds its colours, type, margins and grid, and
//! `lib.typ` lays the slots out with `kit.typ`, the helper every template
//! shares. The package is copied into the document, so the document stands
//! on its own.
//!
//! The page names a starter by id only. A shipped one is built into the
//! app; an own one is found by listing the templates folder, never by
//! joining a name the page sent onto a path.

use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Compiler, Location, MAIN_FILE};
use quoin_source::{DATA_FILE, FRAMES_FILE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::document::{self, SETTINGS_FILE, SKIPPED_FOLDERS, write_atomic};

/// A template's own name and description, kept beside its files and left
/// out of documents made from it.
pub const TEMPLATE_FILE: &str = "template.toml";

/// Own template ids start with this, so they never clash with shipped ones.
pub const OWN_PREFIX: &str = "own-";

/// The starter a new document gets when nothing else is asked for.
pub const DEFAULT_STARTER: &str = "plain";

/// Files a template leaves behind: notes about the document it came from.
const LEFT_BEHIND: &[&str] = &[".quoin/comments.json"];

/// The template package's own folder in a document.
pub const TEMPLATE_FOLDER: &str = "template";

pub struct Shipped {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub main: &'static str,
    /// The same document filled in, for its picture in the gallery.
    pub example: &'static str,
    pub template: Option<Package>,
}

/// A shipped template package, but for the kit they all share.
pub struct Package {
    pub manifest: &'static str,
    pub lib: &'static str,
    pub look: &'static str,
}

/// The helper every shipped template carries as `template/kit.typ`.
pub const KIT: &str = include_str!("../starters/kit.typ");

macro_rules! package {
    ($id:literal) => {
        Some(Package {
            manifest: include_str!(concat!("../starters/", $id, "/template/typst.toml")),
            lib: include_str!(concat!("../starters/", $id, "/template/lib.typ")),
            look: include_str!(concat!("../starters/", $id, "/template/look.toml")),
        })
    };
}

pub const SHIPPED: &[Shipped] = &[
    Shipped {
        id: "plain",
        name: "Plain",
        description: "A title and a blank page.",
        main: include_str!("../starters/plain/main.typ"),
        example: include_str!("../starters/plain/example.typ"),
        template: None,
    },
    Shipped {
        id: "report",
        name: "Report",
        description: "A title block, a summary panel, contents and numbered pages.",
        main: include_str!("../starters/report/main.typ"),
        example: include_str!("../starters/report/example.typ"),
        template: package!("report"),
    },
    Shipped {
        id: "article",
        name: "Article",
        description: "A journal-style page in two columns, with the title and abstract across the top.",
        main: include_str!("../starters/article/main.typ"),
        example: include_str!("../starters/article/example.typ"),
        template: package!("article"),
    },
    Shipped {
        id: "letter",
        name: "Letter",
        description: "Both addresses, a date, a subject line and a sign-off.",
        main: include_str!("../starters/letter/main.typ"),
        example: include_str!("../starters/letter/example.typ"),
        template: package!("letter"),
    },
    Shipped {
        id: "thesis",
        name: "Thesis",
        description: "A title page, abstract, contents and numbered chapters, with room to bind.",
        main: include_str!("../starters/thesis/main.typ"),
        example: include_str!("../starters/thesis/example.typ"),
        template: package!("thesis"),
    },
    Shipped {
        id: "briefing",
        name: "Briefing",
        description: "The key points and what is needed at the top, with the detail below.",
        main: include_str!("../starters/briefing/main.typ"),
        example: include_str!("../starters/briefing/example.typ"),
        template: package!("briefing"),
    },
    Shipped {
        id: "newsletter",
        name: "Newsletter",
        description: "A masthead, a main story with a picture, columns of news and dates.",
        main: include_str!("../starters/newsletter/main.typ"),
        example: include_str!("../starters/newsletter/example.typ"),
        template: package!("newsletter"),
    },
    Shipped {
        id: "poster",
        name: "Poster",
        description: "A large A1 sheet in columns, with a main message to read from across the room.",
        main: include_str!("../starters/poster/main.typ"),
        example: include_str!("../starters/poster/example.typ"),
        template: package!("poster"),
    },
];

impl Shipped {
    /// Every file a document made from this starter begins with, by its
    /// path in the document's folder.
    pub fn files(&self) -> Vec<(String, &'static str)> {
        let mut files = vec![
            (MAIN_FILE.to_string(), self.main),
            (SETTINGS_FILE.to_string(), STARTER_SETTINGS),
        ];
        if let Some(t) = &self.template {
            for (name, text) in [
                ("typst.toml", t.manifest),
                ("lib.typ", t.lib),
                ("look.toml", t.look),
                ("kit.typ", KIT),
            ] {
                files.push((format!("{TEMPLATE_FOLDER}/{name}"), text));
            }
        }
        files
    }
}

pub(crate) const STARTER_SETTINGS: &str = "# Settings for this Quoin document.\n\n# The file Typst starts from.\nmain = \"main.typ\"\n\n# Folders of fonts that travel with the document.\n# fonts = [\"fonts\"]\n\n# Styles the visual editor offers: functions main.typ defines that\n# take one content block, such as #let note(body) = block(body).\n# [editor]\n# paragraph-styles = [\"note\"]\n# character-styles = [\"term\"]\n";

/// One starter as the page lists it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct StarterInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Made by the person, so it can be removed.
    pub own: bool,
}

#[derive(Default, Deserialize)]
struct TemplateFile {
    name: Option<String>,
    description: Option<String>,
}

fn folder<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|d| d.join("templates"))
        .map_err(|e| e.to_string())
}

/// The person's templates in `dir`, sorted by name: every folder with a
/// `main.typ` whose name is a safe id.
pub fn own_templates(dir: &Path) -> Vec<(StarterInfo, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(StarterInfo, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let slug = path.file_name()?.to_str()?.to_owned();
            if !e.file_type().ok()?.is_dir()
                || !crate::presets::valid_id(&slug)
                || Location::find(&path).is_err()
            {
                return None;
            }
            let meta: TemplateFile = fs::read_to_string(path.join(TEMPLATE_FILE))
                .ok()
                .and_then(|t| toml::from_str(&t).ok())
                .unwrap_or_default();
            Some((
                StarterInfo {
                    id: format!("{OWN_PREFIX}{slug}"),
                    name: meta
                        .name
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| slug.clone()),
                    description: meta.description.unwrap_or_default(),
                    own: true,
                },
                path,
            ))
        })
        .collect();
    out.sort_by_key(|a| a.0.name.to_lowercase());
    out
}

/// Every starter: shipped ones first, then the person's own.
pub fn list(dir: &Path) -> Vec<StarterInfo> {
    SHIPPED
        .iter()
        .map(|s| StarterInfo {
            id: s.id.into(),
            name: s.name.into(),
            description: s.description.into(),
            own: false,
        })
        .chain(own_templates(dir).into_iter().map(|(i, _)| i))
        .collect()
}

/// Refuses a folder with anything in it.
pub(crate) fn ensure_empty(folder: &Path) -> Result<(), String> {
    if folder.exists()
        && fs::read_dir(folder)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "{} already exists and is not empty.",
            folder.display()
        ));
    }
    Ok(())
}

/// Copies a document or template folder, leaving behind version control,
/// build output, `template.toml` and the notes in [`LEFT_BEHIND`].
fn copy_tree(from: &Path, to: &Path, base: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let kind = entry.file_type()?;
        let path = entry.path();
        let rel = path
            .strip_prefix(base)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if kind.is_dir() {
            if !SKIPPED_FOLDERS.contains(&name.to_string_lossy().as_ref()) {
                copy_tree(&path, &to.join(&name), base)?;
            }
        } else if kind.is_file() && rel != TEMPLATE_FILE && !LEFT_BEHIND.contains(&rel.as_str()) {
            fs::copy(&path, to.join(&name))?;
        }
    }
    Ok(())
}

/// Makes a new document in `folder` from the starter `id`, looking for own
/// templates in `templates`. The folder may exist only if it is empty. An
/// unknown id is refused, so the page can say so rather than guess.
pub fn create(folder: &Path, id: &str, templates: &Path) -> Result<Location, String> {
    ensure_empty(folder)?;
    if let Some(shipped) = SHIPPED.iter().find(|s| s.id == id) {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let main = named(shipped.main, folder);
        for (path, text) in shipped.files() {
            let text = if path == MAIN_FILE {
                main.as_str()
            } else {
                text
            };
            write_atomic(&folder.join(path), text.as_bytes()).map_err(|e| e.to_string())?;
        }
        return Location::find(folder).map_err(|e| e.to_string());
    }
    let Some((_, from)) = own_templates(templates)
        .into_iter()
        .find(|(info, _)| info.id == id)
    else {
        return Err(format!(
            "There is no template “{}”. It may have been removed.",
            id.strip_prefix(OWN_PREFIX).unwrap_or(id)
        ));
    };
    copy_tree(&from, folder, &from).map_err(|e| e.to_string())?;
    Location::find(folder).map_err(|e| e.to_string())
}

/// A shipped starter's text with "Untitled" in its title and first heading
/// replaced by the document's own name (#124).
fn named(main: &str, folder: &Path) -> String {
    let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
        return main.to_string();
    };
    let name = name.trim();
    if name.is_empty() || name.contains(['\n', '\r']) {
        return main.to_string();
    }
    let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
    let main = main.replacen("title: \"Untitled\"", &format!("title: \"{quoted}\""), 1);
    // The first heading reading exactly "Untitled", whatever the line
    // endings (a Windows checkout may give the starters CRLF).
    let heading = main
        .match_indices("\n= Untitled")
        .find(|(i, m)| matches!(main.as_bytes().get(i + m.len()), Some(b'\n' | b'\r') | None));
    match heading {
        Some((i, m)) => format!(
            "{}\n= {}{}",
            &main[..i],
            quoin_source::escape_markup(name),
            &main[i + m.len()..]
        ),
        None => main,
    }
}

/// A folder name for a template: lower case letters, digits and dashes.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(48).collect();
    if out.is_empty() {
        "template".into()
    } else {
        out
    }
}

/// Keeps the document in `from` as an own template called `name`. A
/// template of the same name is replaced only when `replace` is set.
/// Answers the new template's id.
pub fn save_template(
    from: &Path,
    templates: &Path,
    name: &str,
    description: &str,
    replace: bool,
    blank: bool,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A template needs a name.".into());
    }
    let existing = own_templates(templates)
        .into_iter()
        .find(|(i, _)| i.name.eq_ignore_ascii_case(name));
    let target = match (existing, replace) {
        (Some(_), false) => {
            return Err(format!("There is already a template called “{name}”."));
        }
        (Some((_, path)), true) => {
            fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
            path
        }
        (None, _) => {
            let base = slug(name);
            let mut slug = base.clone();
            let mut n = 2;
            while templates.join(&slug).exists() {
                slug = format!("{base}-{n}");
                n += 1;
            }
            templates.join(slug)
        }
    };
    match blank.then(|| emptied(from)).transpose()?.flatten() {
        Some((main, text)) => {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            for folder in std::iter::once(TEMPLATE_FOLDER.to_string()).chain(font_folders(from)) {
                let own = from.join(&folder);
                if own.is_dir() {
                    copy_tree(&own, &target.join(&folder), from).map_err(|e| e.to_string())?;
                }
            }
            // The helpers of frames and live data go too: the main file may
            // still import them.
            for file in [SETTINGS_FILE, FRAMES_FILE, DATA_FILE] {
                if from.join(file).is_file() {
                    fs::copy(from.join(file), target.join(file)).map_err(|e| e.to_string())?;
                }
            }
            write_atomic(&target.join(main), text.as_bytes()).map_err(|e| e.to_string())?;
        }
        None => copy_tree(from, &target, from).map_err(|e| e.to_string())?,
    }
    let mut text = format!("# A Quoin template.\nname = {}\n", toml_string(name));
    if !description.trim().is_empty() {
        text.push_str(&format!(
            "description = {}\n",
            toml_string(description.trim())
        ));
    }
    write_atomic(&target.join(TEMPLATE_FILE), text.as_bytes()).map_err(|e| e.to_string())?;
    let slug = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(format!("{OWN_PREFIX}{slug}"))
}

/// The main file of the document in `root` and its text with every slot
/// empty, or nothing when it has no slots.
fn emptied(root: &Path) -> Result<Option<(String, String)>, String> {
    let main = Location::find(root).map_err(|e| e.to_string())?.main;
    let text = fs::read_to_string(root.join(&main)).map_err(|e| e.to_string())?;
    let mut config = quoin_source::Config::default();
    for toml in document::editor_declarations(root) {
        let _ = config.add_declarations(&toml);
    }
    let empty = quoin_source::Document::open(text, config).with_empty_slots();
    Ok(empty.map(|text| (main, text)))
}

fn font_folders(root: &Path) -> Vec<String> {
    quoin_compile::Settings::read(root).map_or_else(|_| Vec::new(), |s| s.font_folders())
}

/// A TOML basic string.
fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Removes an own template. Shipped starters cannot be removed.
pub fn remove_template(templates: &Path, id: &str) -> Result<(), String> {
    let Some((_, path)) = own_templates(templates)
        .into_iter()
        .find(|(i, _)| i.id == id)
    else {
        return Err("Only your own templates can be removed.".into());
    };
    fs::remove_dir_all(path).map_err(|e| e.to_string())
}

/// What a new document can start from.
#[tauri::command]
pub fn starters<R: Runtime>(app: AppHandle<R>) -> Result<Vec<StarterInfo>, String> {
    Ok(list(&folder(&app)?))
}

/// Keeps the open document as one of the person's templates.
#[tauri::command]
pub fn save_as_template<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    documents: tauri::State<'_, document::Documents>,
    name: String,
    description: String,
    replace: bool,
    blank: bool,
) -> Result<String, String> {
    let root = documents.root(window.label())?;
    save_template(&root, &folder(&app)?, &name, &description, replace, blank)
}

#[tauri::command]
pub fn remove_template_command<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), String> {
    remove_template(&folder(&app)?, &id)
}

/// Makes a new document folder at `path` from a starter and opens it.
pub fn create_for<R: Runtime>(
    app: &AppHandle<R>,
    path: &Path,
    starter: Option<&str>,
) -> Result<Location, String> {
    create(path, starter.unwrap_or(DEFAULT_STARTER), &folder(app)?)
}

/// The first page of starter `id`, drawn for the gallery (#33): a shipped
/// one filled in, one of the person's own as they kept it. Shipped ones are
/// put together in `work`, since the compiler reads a folder.
fn picture(id: &str, templates: &Path, work: &Path) -> Result<String, String> {
    let folder = match SHIPPED.iter().find(|s| s.id == id) {
        Some(shipped) => {
            let folder = work.join(shipped.id);
            for (path, text) in shipped.files() {
                let text = if path == MAIN_FILE {
                    shipped.example
                } else {
                    text
                };
                let path = folder.join(path);
                fs::create_dir_all(path.parent().unwrap_or(&folder)).map_err(|e| e.to_string())?;
                write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
            }
            folder
        }
        None => own_templates(templates)
            .into_iter()
            .find(|(info, _)| info.id == id)
            .map(|(_, path)| path)
            .ok_or_else(|| format!("There is no template “{id}”."))?,
    };
    let location = Location::find(&folder).map_err(|e| e.to_string())?;
    let mut compiler = Compiler::open(&location).map_err(|e| e.to_string())?;
    compiler
        .compile(&Default::default())
        .pages
        .and_then(|pages| pages.into_iter().next())
        .and_then(|page| page.svg)
        .ok_or_else(|| "It has mistakes in it, so its page cannot be drawn.".to_string())
}

/// The first page of a starter as SVG, for the gallery.
#[tauri::command]
pub async fn starter_picture<R: Runtime>(app: AppHandle<R>, id: String) -> Result<String, String> {
    let templates = folder(&app)?;
    let work = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("gallery");
    tauri::async_runtime::spawn_blocking(move || picture(&id, &templates, &work))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let name = format!("quoin-starters-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn every_shipped_starter_compiles() {
        let dir = temp("shipped");
        let templates = dir.join("templates");
        for s in SHIPPED {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &templates).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            let compiled = compiler.compile(&Default::default());
            assert!(
                compiled
                    .diagnostics
                    .iter()
                    .all(|d| !matches!(d.severity, quoin_compile::Level::Error)),
                "{}: {:?}",
                s.id,
                compiled.diagnostics
            );
            assert!(
                compiled.pages.is_some_and(|p| !p.is_empty()),
                "{} has no pages",
                s.id
            );
            assert!(doc.join(SETTINGS_FILE).is_file());
            assert_eq!(
                doc.join("template/kit.typ").is_file(),
                s.template.is_some(),
                "{}",
                s.id
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// A starter's main file as the visual editor opens it.
    fn mapped(s: &Shipped) -> quoin_source::Document {
        let mut config = quoin_source::Config::default();
        config.add_declarations(STARTER_SETTINGS).unwrap();
        if let Some(t) = &s.template {
            config.add_declarations(t.manifest).unwrap();
        }
        quoin_source::Document::open(s.main, config)
    }

    #[test]
    fn the_visual_editor_owns_every_starters_writing() {
        use quoin_source::BlockKindView;
        for s in SHIPPED {
            let locked: Vec<String> = mapped(s)
                .view()
                .iter()
                .filter(|b| matches!(b.kind, BlockKindView::Locked))
                .map(|b| s.main[b.range.clone()].to_string())
                .filter(|t| {
                    !["#set ", "#show: ", "#import \"template/"]
                        .iter()
                        .any(|start| t.starts_with(start))
                })
                .collect();
            assert!(locked.is_empty(), "{}: {locked:?}", s.id);
        }
    }

    #[test]
    fn every_template_marks_each_of_its_slots() {
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let slots = mapped(s).slots();
            assert!(
                slots.iter().filter(|x| x.main).count() == 1,
                "{}: one main slot",
                s.id
            );
            for slot in &slots {
                assert!(slot.declared, "{}: {} is not declared", s.id, slot.name);
                assert!(slot.marker.is_some(), "{}: no {}", s.id, slot.name);
                assert!(!slot.hint.is_empty(), "{}: {} has no hint", s.id, slot.name);
            }
        }
    }

    /// Fills every slot of a starter's main file with its own name.
    fn filled(s: &Shipped) -> String {
        let mut text = s.main.to_string();
        for slot in mapped(s).slots().iter().rev() {
            let at = slot.content.end;
            text.insert_str(at, &format!("\n\nWords for {}\n\n", slot.name));
        }
        text
    }

    #[test]
    fn empty_slots_show_in_the_preview_and_never_in_an_export() {
        let dir = temp("slots");
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &dir.join("templates")).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            let hints: Vec<String> = mapped(s)
                .slots()
                .iter()
                .filter(|x| x.empty)
                .map(|x| x.hint.clone())
                .collect();
            assert!(!hints.is_empty(), "{}", s.id);
            let sizes: Vec<(f64, f64)> = compiler
                .compile(&Default::default())
                .pages
                .unwrap()
                .iter()
                .map(|p| (p.width, p.height))
                .collect();
            // Compared without spaces: a line may break inside a hint.
            let bare = |t: &str| t.replace(char::is_whitespace, "");
            let page: String = (0..sizes.len())
                .filter_map(|n| compiler.page_text(n))
                .map(|t| bare(&t))
                .collect();
            let web = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
            let web = String::from_utf8(web[0].clone()).unwrap();
            for hint in &hints {
                assert!(page.contains(&bare(hint)), "{}: {hint} not shown", s.id);
                assert!(!web.contains(hint.as_str()), "{}: {hint} exported", s.id);
            }

            // A click on an empty slot says which one it is. The clicks are
            // closer together than the smallest slot's outline.
            let mut missed: Vec<String> = mapped(s)
                .slots()
                .into_iter()
                .filter(|x| x.empty)
                .map(|x| x.name)
                .collect();
            'clicks: for (n, (width, height)) in sizes.iter().enumerate() {
                for at in 0..20 * 65 {
                    let x = f64::from(at % 20) / 20.0 * width;
                    let y = f64::from(at / 20) / 65.0 * height;
                    if let Some(quoin_compile::Target::Slot { name }) =
                        compiler.jump_from_click(n, x, y)
                    {
                        missed.retain(|m| *m != name);
                        if missed.is_empty() {
                            break 'clicks;
                        }
                    }
                }
            }
            assert!(missed.is_empty(), "{}: no click reaches {missed:?}", s.id);

            // Filled, every slot's words are on the pages, in the web page
            // and in Word once each.
            let text = filled(s);
            compiler.set_source(MAIN_FILE, &text).unwrap();
            let out = compiler.compile(&Default::default());
            let pages: String = (0..out.pages.map_or(0, |p| p.len()))
                .filter_map(|n| compiler.page_text(n))
                .collect();
            let web = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
            let web = String::from_utf8(web[0].clone()).unwrap();
            let body = web.split("<body>").nth(1).unwrap_or_default();
            for slot in mapped(s).slots() {
                let words = format!("Words for {}", slot.name);
                assert_eq!(
                    bare(&pages).matches(&bare(&words)).count(),
                    1,
                    "{}: {words}",
                    s.id
                );
                assert_eq!(body.matches(&words).count(), 1, "{}: {words}", s.id);
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_filled_template_meets_the_accessibility_standard() {
        let dir = temp("ua");
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &dir.join("templates")).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            compiler.set_source(MAIN_FILE, &filled(s)).unwrap();
            let format = quoin_compile::ExportFormat::Pdf {
                standard: Some(quoin_compile::PdfKind::Ua1),
            };
            if let Err(why) = compiler.export(&format) {
                panic!("{}: {why:?}", s.id);
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_starter_has_a_picture_with_its_slots_filled() {
        let dir = temp("gallery");
        let templates = dir.join("templates");
        let work = dir.join("work");
        for s in SHIPPED {
            let svg = picture(s.id, &templates, &work).unwrap();
            assert!(svg.starts_with("<svg"), "{}", s.id);
            // Drawn again over the same files.
            assert_eq!(picture(s.id, &templates, &work).unwrap(), svg);
            let mut config = quoin_source::Config::default();
            if let Some(t) = &s.template {
                config.add_declarations(t.manifest).unwrap();
            }
            for slot in quoin_source::Document::open(s.example, config).slots() {
                assert!(!slot.empty && slot.declared, "{}: {}", s.id, slot.name);
            }
        }
        create(&dir.join("doc"), "letter", &templates).unwrap();
        let id = save_template(&dir.join("doc"), &templates, "Mine", "", false, true).unwrap();
        assert!(picture(&id, &templates, &work).unwrap().starts_with("<svg"));
        assert!(picture("own-missing", &templates, &work).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_template_can_be_kept_without_the_writing() {
        let dir = temp("blank");
        let templates = dir.join("templates");
        let doc = dir.join("Harbours");
        create(&doc, "report", &templates).unwrap();
        let main = doc.join(MAIN_FILE);
        let text = fs::read_to_string(&main).unwrap();
        let text = text.replacen(
            "#set text",
            "#import \"/quoin-frames.typ\": *\n#set text",
            1,
        );
        fs::write(&main, format!("{text}\n#image(\"assets/a.png\")\n")).unwrap();
        fs::write(doc.join(FRAMES_FILE), "#let frame(..x) = none\n").unwrap();
        fs::create_dir_all(doc.join("assets")).unwrap();
        fs::write(doc.join("assets/a.png"), "x").unwrap();
        let look = doc.join("template/look.toml");
        let mine = fs::read_to_string(&look)
            .unwrap()
            .replace("#9a3412", "#005a9c");
        fs::write(&look, &mine).unwrap();

        let id = save_template(&doc, &templates, "House", "", false, true).unwrap();
        let next = dir.join("Next");
        let location = create(&next, &id, &templates).unwrap();
        assert!(!next.join("assets").exists());
        assert_eq!(
            fs::read_to_string(next.join("template/look.toml")).unwrap(),
            mine
        );
        let made = fs::read_to_string(next.join(MAIN_FILE)).unwrap();
        assert!(made.contains("#slot(\"summary\")") && !made.contains("Background"));
        let mut compiler = Compiler::open(&location).unwrap();
        assert!(compiler.compile(&Default::default()).pages.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    /// WCAG's contrast ratio between two `#rrggbb` colours.
    fn contrast(a: &str, b: &str) -> f64 {
        let light = |hex: &str| {
            let part = |i: usize| {
                let c = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn template_colours_have_enough_contrast_to_read() {
        for s in SHIPPED {
            let Some(t) = &s.template else { continue };
            let look: toml::Table = t.look.parse().unwrap();
            let colour = |name: &str| look["colours"][name].as_str().unwrap().to_string();
            for ink in ["text", "headings", "accent"] {
                for paper in ["#ffffff".to_string(), colour("tint")] {
                    let ratio = contrast(&colour(ink), &paper);
                    assert!(ratio >= 4.5, "{}: {ink} on {paper} is {ratio:.1}", s.id);
                }
            }
        }
    }

    #[test]
    fn an_own_template_round_trips() {
        let dir = temp("own");
        let templates = dir.join("templates");
        let source = dir.join("thesis");
        create(&source, "report", &templates).unwrap();
        fs::create_dir_all(source.join(".quoin")).unwrap();
        fs::write(source.join(".quoin/comments.json"), "[]").unwrap();
        fs::write(source.join(".quoin/words.txt"), "quoin\n").unwrap();
        fs::create_dir_all(source.join(".git")).unwrap();
        fs::write(source.join("logo.svg"), "<svg/>").unwrap();

        let id = save_template(
            &source,
            &templates,
            "My \"thesis\"",
            "Chapters",
            false,
            false,
        )
        .unwrap();
        assert_eq!(list(&templates).last().unwrap().name, "My \"thesis\"");
        remove_template(&templates, &id).unwrap();
        let id = save_template(&source, &templates, "My thesis", "Chapters", false, false).unwrap();
        assert_eq!(id, "own-my-thesis");
        assert!(save_template(&source, &templates, "my thesis", "", false, false).is_err());
        assert_eq!(
            save_template(&source, &templates, "My thesis", "Again", true, false).unwrap(),
            id
        );

        let listed = list(&templates);
        let own = listed.iter().find(|s| s.own).unwrap();
        assert_eq!(
            (own.name.as_str(), own.description.as_str()),
            ("My thesis", "Again")
        );
        assert_eq!(listed.iter().filter(|s| !s.own).count(), SHIPPED.len());

        let made = dir.join("chapter one");
        create(&made, &id, &templates).unwrap();
        assert!(made.join("logo.svg").is_file());
        assert!(made.join(".quoin/words.txt").is_file());
        assert!(!made.join(".quoin/comments.json").exists());
        assert!(!made.join(".git").exists());
        assert!(!made.join(TEMPLATE_FILE).exists());

        assert!(create(&dir.join("x"), "own-missing", &templates).is_err());
        assert!(create(&dir.join("y"), "../thesis", &templates).is_err());
        assert!(create(&made, "plain", &templates).is_err(), "not empty");

        remove_template(&templates, &id).unwrap();
        assert!(remove_template(&templates, "plain").is_err());
        assert!(list(&templates).iter().all(|s| !s.own));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn slugs_are_safe_ids() {
        assert_eq!(slug("  Annual Report (2027)! "), "annual-report-2027");
        assert_eq!(slug("ÉÉ"), "template");
        assert!(crate::presets::valid_id(&slug(&"a".repeat(200))));
    }

    #[test]
    fn a_new_plain_document_takes_its_name_as_title() {
        let dir = temp("named");
        let doc = dir.join("Annual report #2");
        let location = create(&doc, "plain", &dir.join("templates")).unwrap();
        let _ = location;
        let text = fs::read_to_string(doc.join(MAIN_FILE)).unwrap();
        assert!(text.contains("title: \"Annual report #2\""), "{text}");
        assert!(text.contains("\n= Annual report \\#2"), "{text}");
        assert!(!text.contains("Untitled"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }
}
