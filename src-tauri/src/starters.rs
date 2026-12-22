// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a new document starts from (issue #42): a few starters that ship
//! with Quoin, and the person's own templates, which are document folders
//! kept in `<config>/templates/<id>/`.
//!
//! The page names a starter by id only. A shipped one is a single
//! `main.typ` built into the app; an own one is found by listing the
//! templates folder, never by joining a name the page sent onto a path.

use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE};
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

pub struct Shipped {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub main: &'static str,
}

pub const SHIPPED: &[Shipped] = &[
    Shipped {
        id: "plain",
        name: "Plain",
        description: "A title and a blank page.",
        main: include_str!("../starters/plain/main.typ"),
    },
    Shipped {
        id: "report",
        name: "Report",
        description: "Summary, background, findings and recommendations, with page numbers and contents.",
        main: include_str!("../starters/report/main.typ"),
    },
    Shipped {
        id: "article",
        name: "Article",
        description: "Abstract, introduction, method, results and discussion, set for a journal-style page.",
        main: include_str!("../starters/article/main.typ"),
    },
    Shipped {
        id: "letter",
        name: "Letter",
        description: "Addresses, date, greeting and sign-off.",
        main: include_str!("../starters/letter/main.typ"),
    },
];

const STARTER_SETTINGS: &str = "# Settings for this Quoin document.\n\n# The file Typst starts from.\nmain = \"main.typ\"\n\n# Folders of fonts that travel with the document.\n# fonts = [\"fonts\"]\n\n# Styles the visual editor offers: functions main.typ defines that\n# take one content block, such as #let note(body) = block(body).\n# [editor]\n# paragraph-styles = [\"note\"]\n# character-styles = [\"term\"]\n";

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
                || !path.join(MAIN_FILE).is_file()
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

fn ensure_empty(folder: &Path) -> Result<(), String> {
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
        write_atomic(&folder.join(MAIN_FILE), main.as_bytes()).map_err(|e| e.to_string())?;
        write_atomic(&folder.join(SETTINGS_FILE), STARTER_SETTINGS.as_bytes())
            .map_err(|e| e.to_string())?;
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
    copy_tree(from, &target, from).map_err(|e| e.to_string())?;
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
) -> Result<String, String> {
    let root = documents.root(window.label())?;
    save_template(&root, &folder(&app)?, &name, &description, replace)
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

#[cfg(test)]
mod tests {
    use super::*;
    use quoin_compile::Compiler;

    fn temp(name: &str) -> PathBuf {
        let name = format!("quoin-starters-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn every_shipped_starter_compiles_and_has_a_title() {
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
            assert!(s.main.contains("#set document(title:"), "{}", s.id);
            assert!(doc.join(SETTINGS_FILE).is_file());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_visual_editor_owns_every_starters_writing() {
        use quoin_source::{BlockKindView, Config, Document};
        for s in SHIPPED {
            let doc = Document::open(s.main, Config::default());
            let blocks = doc.view();
            let locked: Vec<&str> = blocks
                .iter()
                .filter(|b| matches!(b.kind, BlockKindView::Locked))
                .map(|b| &s.main[b.range.clone()])
                .filter(|t| !t.starts_with("#set ") && !t.starts_with("#outline("))
                .collect();
            assert!(locked.is_empty(), "{}: {locked:?}", s.id);
            assert!(
                blocks
                    .iter()
                    .any(|b| matches!(b.kind, BlockKindView::Heading { level: 1 }))
                    || s.id == "letter",
                "{} has no title heading",
                s.id
            );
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

        let id = save_template(&source, &templates, "My \"thesis\"", "Chapters", false).unwrap();
        assert_eq!(list(&templates).last().unwrap().name, "My \"thesis\"");
        remove_template(&templates, &id).unwrap();
        let id = save_template(&source, &templates, "My thesis", "Chapters", false).unwrap();
        assert_eq!(id, "own-my-thesis");
        assert!(save_template(&source, &templates, "my thesis", "", false).is_err());
        assert_eq!(
            save_template(&source, &templates, "My thesis", "Again", true).unwrap(),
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
