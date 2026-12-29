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
use std::path::{Component, Path, PathBuf};

use quoin_compile::{Compiler, Location, MAIN_FILE};
use quoin_source::{DATA_FILE, FRAMES_FILE, INDEX_FILE, STYLES_FILE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::dialogs::{self, Pick, Start};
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
        id: "invoice",
        name: "Invoice",
        description: "A table of items with a total, and how to pay. It does for a quote or a receipt too.",
        main: include_str!("../starters/invoice/main.typ"),
        example: include_str!("../starters/invoice/example.typ"),
        template: package!("invoice"),
    },
    Shipped {
        id: "agreement",
        name: "Agreement",
        description: "A contract with numbered clauses, schedules and places to sign.",
        main: include_str!("../starters/agreement/main.typ"),
        example: include_str!("../starters/agreement/example.typ"),
        template: package!("agreement"),
    },
    Shipped {
        id: "certificate",
        name: "Certificate",
        description: "On its side with a line round it, a name in large letters and places to sign. A list of names makes one for each.",
        main: include_str!("../starters/certificate/main.typ"),
        example: include_str!("../starters/certificate/example.typ"),
        template: package!("certificate"),
    },
    Shipped {
        id: "leaflet",
        name: "Leaflet",
        description: "A sheet to print on both sides and fold in three, with each part in its place.",
        main: include_str!("../starters/leaflet/main.typ"),
        example: include_str!("../starters/leaflet/example.typ"),
        template: package!("leaflet"),
    },
    Shipped {
        id: "cv",
        name: "CV",
        description: "Your work, study and skills in one column, easy to read and to sort.",
        main: include_str!("../starters/cv/main.typ"),
        example: include_str!("../starters/cv/example.typ"),
        template: package!("cv"),
    },
    Shipped {
        id: "minutes",
        name: "Minutes",
        description: "Who was there, numbered items, and the actions in one place.",
        main: include_str!("../starters/minutes/main.typ"),
        example: include_str!("../starters/minutes/example.typ"),
        template: package!("minutes"),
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
        id: "play",
        name: "Play script",
        description: "Names, speeches and directions for the stage, where Return goes on from one to the next.",
        main: include_str!("../starters/play/main.typ"),
        example: include_str!("../starters/play/example.typ"),
        template: package!("play"),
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
    /// Has slots, so a document that is written already can move to it.
    pub slots: bool,
}

#[derive(Default, Deserialize)]
struct TemplateFile {
    name: Option<String>,
    description: Option<String>,
}

pub(crate) fn folder<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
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
                    slots: !document::editor_config(&path).slots.is_empty(),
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
            slots: s.template.is_some(),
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
        fs::create_dir_all(folder).map_err(crate::words::words)?;
        let main = named(shipped.main, folder);
        for (path, text) in shipped.files() {
            let text = if path == MAIN_FILE {
                main.as_str()
            } else {
                text
            };
            write_atomic(&folder.join(path), text.as_bytes()).map_err(crate::words::words)?;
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
    copy_tree(&from, folder, &from).map_err(crate::words::words)?;
    Location::find(folder).map_err(|e| e.to_string())
}

/// A shipped starter's text with "Untitled" in its settings and on its page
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
    let title = format!("#title[{}]", quoin_source::escape_markup(name));
    main.replacen("#title[Untitled]", &title, 1)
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

/// Keeps the document at `from` as an own template called `name`, without
/// its writing when `blank`. A template of the same name is replaced only
/// when `replace` is set. Answers the new template's id.
///
/// The template is put together beside the others and takes its place once
/// it is whole, so when anything fails the one it replaces is still there.
pub fn save_template(
    from: &Location,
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
    let (slug, old) = match (existing, replace) {
        (Some(_), false) => {
            return Err(format!("There is already a template called “{name}”."));
        }
        (Some((_, path)), true) => {
            let slug = path.file_name().map(|n| n.to_string_lossy().into_owned());
            (slug.unwrap_or_default(), Some(path))
        }
        (None, _) => (free_slug(templates, name), None),
    };
    // A name with a dot is never listed as a template.
    let making = templates.join(format!(".{slug}.making"));
    let _ = fs::remove_dir_all(&making);
    let done = put_together(from, &making, name, description, blank)
        .and_then(|()| swap_in(&making, &templates.join(&slug), old.as_deref()));
    if let Err(why) = done {
        let _ = fs::remove_dir_all(&making);
        return Err(why);
    }
    Ok(format!("{OWN_PREFIX}{slug}"))
}

/// A folder name for the template `name` that no other has.
fn free_slug(templates: &Path, name: &str) -> String {
    let base = slug(name);
    let mut slug = base.clone();
    let mut n = 2;
    while templates.join(&slug).exists() {
        slug = format!("{base}-{n}");
        n += 1;
    }
    slug
}

/// A template made from a Word file, and what to know of it.
#[derive(Debug, Serialize)]
pub struct FromWord {
    pub id: String,
    pub name: String,
    /// Sentences for the person.
    pub notes: Vec<String>,
}

/// Makes one of the person's templates from the Word file at `source`
/// (#312), called what the file is. The file is only read.
pub fn from_word(templates: &Path, source: &Path) -> Result<FromWord, String> {
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned());
    let stem = stem.unwrap_or_default().trim().to_string();
    let stem = if stem.is_empty() {
        "Word file".into()
    } else {
        stem
    };
    let taken: Vec<String> = own_templates(templates)
        .into_iter()
        .map(|(i, _)| i.name.to_lowercase())
        .collect();
    let mut name = stem.clone();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{stem} {n}");
        n += 1;
    }
    let made = quoin_import::template(source, &name)?;
    let slug = free_slug(templates, &name);
    let making = templates.join(format!(".{slug}.making"));
    let _ = fs::remove_dir_all(&making);
    let done = write_from_word(&making, &made, &name, source).and_then(|missing| {
        fs::rename(&making, templates.join(&slug)).map_err(crate::words::words)?;
        Ok(missing)
    });
    let missing = match done {
        Ok(missing) => missing,
        Err(why) => {
            let _ = fs::remove_dir_all(&making);
            return Err(why);
        }
    };
    let mut notes = made.notes;
    if !missing.is_empty() {
        let (are, them) = if missing.len() == 1 {
            ("is", "it")
        } else {
            ("are", "them")
        };
        if missing.iter().any(|font| font.starts_with("Aptos")) {
            notes.insert(0, format!("About Aptos: {}", quoin_compile::APTOS));
        }
        notes.insert(
            0,
            format!(
                "{} {are} not on this computer, so another font stands in. Install {them}, or choose others in the template editor.",
                missing.join(", ").replacen(", ", " and ", usize::from(missing.len() == 2))
            ),
        );
    }
    Ok(FromWord {
        id: format!("{OWN_PREFIX}{slug}"),
        name,
        notes,
    })
}

/// Writes the template into the folder `to` and tries it. Answers the fonts
/// it asks for that are not on this computer.
fn write_from_word(
    to: &Path,
    made: &quoin_import::Template,
    name: &str,
    source: &Path,
) -> Result<Vec<String>, String> {
    let file = |path: &str, bytes: &[u8]| -> Result<(), String> {
        let path = document::inside(to, path)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(crate::words::words)?;
        }
        write_atomic(&path, bytes).map_err(crate::words::words)
    };
    fs::create_dir_all(to).map_err(crate::words::words)?;
    for (path, bytes) in &made.files {
        file(path, bytes)?;
    }
    file(&format!("{TEMPLATE_FOLDER}/kit.typ"), KIT.as_bytes())?;
    file(SETTINGS_FILE, STARTER_SETTINGS.as_bytes())?;
    let from = source.file_name().map(|n| n.to_string_lossy());
    let about = format!("Made from {}.", from.unwrap_or_default());
    file(TEMPLATE_FILE, about_template(name, &about).as_bytes())?;

    let location = Location::find(to).map_err(|e| e.to_string())?;
    let mut compiler = Compiler::open(&location).map_err(|e| e.to_string())?;
    if compiler.compile(&Default::default()).pages.is_none() {
        return Err("Quoin could not make a template that works from that file. Nothing was saved. You can still bring its writing in with Import.".into());
    }
    let here: Vec<String> = compiler
        .font_families()
        .into_iter()
        .map(|f| f.name.to_lowercase())
        .collect();
    let gone = made
        .fonts
        .iter()
        .filter(|f| !here.contains(&f.to_lowercase()));
    Ok(gone.cloned().collect())
}

/// Moves the finished folder `made` to `target`, in place of `old` if there
/// is one, which comes back when the move fails.
fn swap_in(made: &Path, target: &Path, old: Option<&Path>) -> Result<(), String> {
    let Some(old) = old else {
        return fs::rename(made, target).map_err(crate::words::words);
    };
    let aside = made.with_extension("old");
    let _ = fs::remove_dir_all(&aside);
    fs::rename(old, &aside).map_err(crate::words::words)?;
    if let Err(e) = fs::rename(made, target) {
        let _ = fs::rename(&aside, old);
        return Err(crate::words::words(e));
    }
    let _ = fs::remove_dir_all(&aside);
    Ok(())
}

/// Writes a template made from the document at `from` into the folder `to`.
fn put_together(
    from: &Location,
    to: &Path,
    name: &str,
    description: &str,
    blank: bool,
) -> Result<(), String> {
    let root = &from.root;
    if blank {
        let text = emptied(from)?;
        fs::create_dir_all(to).map_err(crate::words::words)?;
        for folder in std::iter::once(TEMPLATE_FOLDER.to_string()).chain(font_folders(root)) {
            let own = root.join(&folder);
            if own.is_dir() {
                copy_tree(&own, &to.join(&folder), root).map_err(crate::words::words)?;
            }
        }
        // The helpers of frames and live data go too, and the document's own
        // styles: the main file may still import them.
        for file in [
            SETTINGS_FILE,
            FRAMES_FILE,
            DATA_FILE,
            INDEX_FILE,
            STYLES_FILE,
        ] {
            if root.join(file).is_file() {
                fs::copy(root.join(file), to.join(file)).map_err(crate::words::words)?;
            }
        }
        write_atomic(&to.join(&from.main), text.as_bytes()).map_err(crate::words::words)?;
        copy_named(root, to)?;
    } else {
        copy_tree(root, to, root).map_err(crate::words::words)?;
    }
    // Someone can open a file that its folder would not start from. A
    // document made from the template has to start from it all the same.
    if Location::find(to).ok().map(|l| l.main).as_ref() != Some(&from.main) {
        let settings = to.join(SETTINGS_FILE);
        let kept = fs::read_to_string(&settings).unwrap_or_default();
        let text = starting_from(&kept, &from.main);
        write_atomic(&settings, text.as_bytes()).map_err(crate::words::words)?;
        Location::find(to).map_err(|e| e.to_string())?;
    }
    let text = about_template(name, description);
    write_atomic(&to.join(TEMPLATE_FILE), text.as_bytes()).map_err(crate::words::words)
}

/// What a [`TEMPLATE_FILE`] says.
fn about_template(name: &str, description: &str) -> String {
    let mut text = format!("# A Quoin template.\nname = {}\n", toml_string(name));
    if !description.trim().is_empty() {
        text.push_str(&format!(
            "description = {}\n",
            toml_string(description.trim())
        ));
    }
    text
}

/// `settings` with `main` as the file Typst starts from, in place of the one
/// it names now if it names one.
fn starting_from(settings: &str, main: &str) -> String {
    #[derive(serde::Deserialize)]
    struct Named {
        main: Option<toml::Spanned<toml::Value>>,
    }
    let main = toml_string(main);
    match toml::from_str::<Named>(settings).map(|n| n.main) {
        Ok(Some(old)) => {
            let old = old.span();
            format!("{}{main}{}", &settings[..old.start], &settings[old.end..])
        }
        _ => format!("main = {main}\n{settings}"),
    }
}

/// Copies from `root` every file that the files already in `to` name, such
/// as a logo in a page header or a file of the document's own functions,
/// and those that these name in turn.
fn copy_named(root: &Path, to: &Path) -> Result<(), String> {
    let mut waiting = document::list_files(to);
    while let Some(file) = waiting.pop() {
        if !names_files(&file) {
            continue;
        }
        for named in paths_in(&file, &read(&to.join(&file))?) {
            let (own, copy) = (root.join(&named), to.join(&named));
            if !own.is_file() || copy.exists() {
                continue;
            }
            if let Some(folder) = copy.parent() {
                fs::create_dir_all(folder).map_err(crate::words::words)?;
            }
            fs::copy(own, copy).map_err(crate::words::words)?;
            waiting.push(named);
        }
    }
    Ok(())
}

/// Whether other files can be named in one called `file`.
fn names_files(file: &str) -> bool {
    file.ends_with(".typ") || file.ends_with(".toml")
}

/// What may be a path in `text`, the words of `file`, each from the
/// document's folder.
fn paths_in(file: &str, text: &str) -> Vec<String> {
    let names = if file.ends_with(".typ") {
        quoin_source::strings_in(text)
    } else {
        toml_strings(text)
    };
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    // Typst reads a path from the file it is in, or from the document's
    // folder when it starts with a slash.
    let place = |name: &String| match name.strip_prefix('/') {
        Some(rest) => tidy(Path::new(rest)),
        None => tidy(&folder.join(name)),
    };
    names.iter().filter_map(place).collect()
}

/// The files in the template folder `own` that its `files` and the text of
/// its main file name, and those that these name in turn.
pub(crate) fn named_by(
    own: &Path,
    files: &[(String, Vec<u8>)],
    main: &str,
) -> Result<Vec<String>, String> {
    let mut waiting = paths_in(MAIN_FILE, main);
    for (file, bytes) in files.iter().filter(|(f, _)| names_files(f)) {
        waiting.extend(paths_in(file, &String::from_utf8_lossy(bytes)));
    }
    let mut out: Vec<String> = Vec::new();
    while let Some(file) = waiting.pop() {
        let known = out.contains(&file) || files.iter().any(|(f, _)| *f == file);
        if known || !own.join(&file).is_file() {
            continue;
        }
        if names_files(&file) {
            waiting.extend(paths_in(&file, &read(&own.join(&file))?));
        }
        out.push(file);
    }
    Ok(out)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| {
        format!(
            "{} cannot be read: {}",
            path.display(),
            crate::words::words(e)
        )
    })
}

/// `path` without `.` and `..`, with forward slashes. Nothing when it leads
/// out of the document.
fn tidy(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(p) => parts.push(p.to_str()?.to_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Every string in a TOML file.
fn toml_strings(text: &str) -> Vec<String> {
    fn walk(value: toml::Value, out: &mut Vec<String>) {
        match value {
            toml::Value::String(s) => out.push(s),
            toml::Value::Array(a) => a.into_iter().for_each(|v| walk(v, out)),
            toml::Value::Table(t) => t.into_iter().for_each(|(_, v)| walk(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(table) = text.parse::<toml::Table>() {
        walk(toml::Value::Table(table), &mut out);
    }
    out
}

/// The main file's text with every slot empty.
pub(crate) fn emptied(from: &Location) -> Result<String, String> {
    let text = read(&from.root.join(&from.main))?;
    quoin_source::Document::open(text, document::editor_config(&from.root))
        .with_empty_slots()
        .ok_or_else(|| {
            "This document’s template names no slots, so its writing cannot be told apart from the rest and would have gone into the new template. Nothing was saved. Save it with the writing instead, or put the slots in template/typst.toml right first.".into()
        })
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
    fs::remove_dir_all(path).map_err(crate::words::words)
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
    let from = documents.as_written(window.label())?.0;
    save_template(&from, &folder(&app)?, &name, &description, replace, blank)
}

/// Asks which Word file to make a template from.
#[tauri::command]
pub async fn pick_word_template<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        "Make a template from a Word file",
        |dialog| dialog.add_filter("Word files", quoin_import::TEMPLATE_EXTENSIONS),
    )
    .await
}

/// Makes one of the person's templates from the Word file at `source`.
#[tauri::command]
pub async fn template_from_word<R: Runtime>(
    app: AppHandle<R>,
    source: PathBuf,
) -> Result<FromWord, String> {
    let templates = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || from_word(&templates, &source))
        .await
        .map_err(|e| e.to_string())?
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
                fs::create_dir_all(path.parent().unwrap_or(&folder))
                    .map_err(crate::words::words)?;
                write_atomic(&path, text.as_bytes()).map_err(crate::words::words)?;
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
    fn a_word_file_becomes_one_of_the_persons_templates() {
        let dir = temp("from-word");
        let templates = dir.join("templates");
        let word = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../crates/quoin-import/tests/word/harbour.docx");
        let made = from_word(&templates, &word).unwrap();
        assert_eq!(
            (made.id.as_str(), made.name.as_str()),
            ("own-harbour", "harbour")
        );
        // Neither of its fonts is on every computer.
        if made.notes.len() > 1 {
            assert!(
                made.notes[0].contains("not on this computer"),
                "{:?}",
                made.notes
            );
        }
        // Another of the same name does not take its place.
        let again = from_word(&templates, &word).unwrap();
        assert_eq!(
            (again.id.as_str(), again.name.as_str()),
            ("own-harbour-2", "harbour 2")
        );
        let own: Vec<String> = own_templates(&templates)
            .into_iter()
            .map(|(i, _)| i.description)
            .collect();
        assert_eq!(own, ["Made from harbour.docx.", "Made from harbour.docx."]);

        assert!(picture(&made.id, &templates, &dir.join("work")).is_ok());
        let document = create(&dir.join("mine"), &made.id, &templates).unwrap();
        assert!(emptied(&document).is_ok());
        assert!(from_word(&templates, &dir.join("gone.dotx")).is_err());
        let left = fs::read_dir(&templates).unwrap().count();
        assert_eq!(left, 2);
        let _ = fs::remove_dir_all(&dir);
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

    #[test]
    fn a_contents_list_is_in_the_other_formats_too() {
        let dir = temp("contents");
        let templates = dir.join("templates");
        for id in ["report", "thesis"] {
            let location = create(&dir.join(id), id, &templates).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            let page = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
            let page = String::from_utf8(page.concat()).unwrap();
            assert!(page.contains(">Contents</h"), "{id}: {page}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_can_start_in_the_main_part_of_every_template() {
        let dir = temp("pages");
        let templates = dir.join("templates");
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &templates).unwrap();
            let mut mapped = mapped(s);
            let slots = mapped.slots();
            let body = slots.iter().find(|s| s.main).unwrap();
            let (patch, _) = mapped
                .insert_page_break(body.content.end, quoin_source::NextPage::Any, None)
                .unwrap();
            mapped.apply(&patch).unwrap();
            fs::write(doc.join(MAIN_FILE), mapped.source()).unwrap();
            let compiled = Compiler::open(&location)
                .unwrap()
                .compile(&Default::default());
            assert!(
                compiled.pages.is_some_and(|p| p.len() > 1),
                "{}: {:?}",
                s.id,
                compiled.diagnostics
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_first_heading_of_every_template_is_number_one() {
        let dir = temp("numbers");
        let templates = dir.join("templates");
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &templates).unwrap();
            // Every slot has something in it, so each prints its label too.
            let main = s
                .example
                .replacen("#show:", "#set heading(numbering: \"1.1\")\n#show:", 1);
            assert!(main.contains("numbering"), "{}", s.id);
            fs::write(doc.join(MAIN_FILE), main).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            assert!(compiler.compile(&Default::default()).pages.is_some());
            let printed = compiler.printed();
            let one = |b: &quoin_compile::Beside| b.words.trim_end_matches('.') == "1";
            let headings = s.example.contains("\n= ");
            assert!(!headings || printed.beside.iter().any(one), "{}", s.id);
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
                    ![
                        "#set ",
                        "#show: ",
                        "#show link: ",
                        "#show table: ",
                        "#show table.cell: ",
                        "#show figure.where(kind: table): ",
                        "#import \"template/",
                    ]
                    .iter()
                    .any(|start| t.starts_with(start))
                })
                .collect();
            assert!(locked.is_empty(), "{}: {locked:?}", s.id);
        }
    }

    #[test]
    fn a_long_table_goes_on_over_the_pages_of_every_starter() {
        let cells: String = (0..150).map(|n| format!("[{n}], [Hull], ")).collect();
        let table = format!(
            "\n#figure(table(columns: 2, table.header([No], [Port]), {cells}), caption: [Ports])\n"
        );
        for s in SHIPPED {
            let tmp = tempfile::tempdir().unwrap();
            let doc = tmp.path().join("doc");
            create(&doc, s.id, tmp.path()).unwrap();
            // Among the writing, and not in a part that stays whole.
            let main = mapped(s).slots().into_iter().find(|x| x.main);
            let marker = main.map(|x| format!("#slot(\"{}\")\n", x.name));
            let text = match marker {
                Some(m) => s.main.replacen(&m, &format!("{m}{table}"), 1),
                None => format!("{}{table}", s.main),
            };
            assert!(text.contains(&table));
            fs::write(doc.join(MAIN_FILE), text).unwrap();
            let mut compiler = Compiler::open(&Location::find(&doc).unwrap()).unwrap();
            let drawn = compiler.compile(&Default::default());
            assert!(
                drawn.diagnostics.is_empty(),
                "{}: {:?}",
                s.id,
                drawn.diagnostics
            );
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

    #[test]
    fn the_reviewers_marks_reach_every_page_of_every_template() {
        let dir = temp("across");
        let templates = dir.join("templates");
        for s in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let doc = dir.join(s.id);
            let location = create(&doc, s.id, &templates).unwrap();
            // A newsletter has nothing to print until something is written.
            let mut main = mapped(s);
            let body = main.slots().into_iter().find(|x| x.main).unwrap();
            let words = main.insert_block(body.content.start, "Some words.");
            main.apply_locked(&words.unwrap()).unwrap();
            fs::write(doc.join("main.typ"), main.source()).unwrap();
            let pages = || {
                let mut compiler = Compiler::open(&location).unwrap();
                compiler.export(&quoin_compile::ExportFormat::Svg).unwrap()
            };
            let without = pages();
            let mut want = main.running();
            want.mark = "DRAFT".into();
            let patch = main.set_running(&want).unwrap();
            main.apply_locked(&patch).unwrap();
            fs::write(doc.join("main.typ"), main.source()).unwrap();
            let with = pages();
            assert_eq!(with.len(), without.len(), "{}", s.id);
            assert!(
                with.iter().zip(&without).all(|(a, b)| a != b),
                "{}: a page has no words across it",
                s.id
            );
            let lines = main.set_doc_setting("par.line", "numbering", Some("\"1\""));
            main.apply_locked(&lines.unwrap()).unwrap();
            fs::write(doc.join("main.typ"), main.source()).unwrap();
            // A cover may have no lines of text to number.
            let numbered = pages();
            assert!(numbered.last() != with.last(), "{}: no numbers", s.id);
        }
        let _ = fs::remove_dir_all(&dir);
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
    fn an_empty_slot_has_one_line_and_no_more() {
        // Another line would stay behind as an empty paragraph once the
        // first is written on.
        for s in SHIPPED {
            assert!(!s.main.contains("\n\n\n\n\n"), "{}", s.id);
        }
    }

    #[test]
    fn empty_slots_and_prompts_show_in_the_preview_and_never_in_an_export() {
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
            let new = mapped(s);
            let prompts: Vec<String> = (0..new.blocks().len())
                .filter_map(|b| new.prompt(b))
                .map(|(_, words)| new.source()[words].to_string())
                .collect();
            assert!(!prompts.is_empty(), "{}", s.id);
            let sizes: Vec<(f64, f64)> = compiler
                .compile(&Default::default())
                .pages
                .unwrap()
                .iter()
                .map(|p| (p.width, p.height))
                .collect();
            // Compared without spaces and hyphens: a line may break inside a
            // hint, and in a word of a prompt. A play has names in capitals.
            let bare = |t: &str| {
                t.to_lowercase().replace(
                    |c: char| c.is_whitespace() || "-\u{ad}\u{2010}".contains(c),
                    "",
                )
            };
            let page: String = (0..sizes.len())
                .filter_map(|n| compiler.page_text(n))
                .map(|t| bare(&t))
                .collect();
            let web = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
            let web = String::from_utf8(web[0].clone()).unwrap();
            for hint in hints.iter().chain(&prompts) {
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
    fn a_template_s_own_words_are_in_the_document_s_language() {
        // Each language has a word for each name.
        let rows = KIT.split_once("#let _words = (\n").unwrap().1;
        let rows: Vec<&str> = rows.lines().take_while(|l| *l != ")").collect();
        assert!(rows.len() > 45, "{}", rows.len());
        for row in rows {
            assert_eq!(row.matches("\", \"").count(), 11, "{row}");
        }
        let dir = temp("words");
        for (id, own) in [
            ("article", ["Résumé</h", "<strong>Mots-clés\u{a0}:"]),
            ("briefing", ["Points clés</h", "Ce qui est attendu</h"]),
            ("minutes", ["Présents</h", "Actions</h"]),
            ("newsletter", ["Dates</h", "Contact</h"]),
            ("report", ["Synthèse</h", "Table des matières</h"]),
            ("thesis", ["Résumé</h", "Remerciements</h"]),
        ] {
            let location = create(&dir.join(id), id, &dir.join("templates")).unwrap();
            let mut compiler = Compiler::open(&location).unwrap();
            let starter = SHIPPED.iter().find(|s| s.id == id).unwrap();
            let text = filled(starter);
            let french = text.replace(
                "#set text(lang: \"en\", region: \"gb\")",
                "#set text(lang: \"fr\")",
            );
            assert_ne!(text, french, "{id}");
            compiler.set_source(MAIN_FILE, &french).unwrap();
            let page = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
            let page = String::from_utf8(page.concat()).unwrap();
            for words in own {
                assert!(page.contains(words), "{id}: {words} is not in {page}");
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
        let id = save_template(
            &Location::find(&dir.join("doc")).unwrap(),
            &templates,
            "Mine",
            "",
            false,
            true,
        )
        .unwrap();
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

        let id = save_template(
            &Location::find(&doc).unwrap(),
            &templates,
            "House",
            "",
            false,
            true,
        )
        .unwrap();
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

    #[test]
    fn a_template_is_replaced_only_by_a_whole_one() {
        let dir = temp("replace");
        let templates = dir.join("templates");
        let doc = dir.join("doc");
        let from = create(&doc, "report", &templates).unwrap();
        let id = save_template(&from, &templates, "House", "First", false, true).unwrap();
        let before = fs::read_to_string(templates.join("house").join(MAIN_FILE)).unwrap();

        // No slots to empty: the writing would go in, so nothing is saved.
        let plain = dir.join("plain");
        let plain = create(&plain, "plain", &templates).unwrap();
        let why = save_template(&plain, &templates, "House", "", true, true).unwrap_err();
        assert!(why.contains("Nothing was saved"), "{why}");
        // A mistake in the manifest is the same.
        let manifest = doc.join("template/typst.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        fs::write(&manifest, "[tool.quoin\n").unwrap();
        assert!(save_template(&from, &templates, "House", "", true, true).is_err());
        assert_eq!(
            fs::read_to_string(templates.join("house").join(MAIN_FILE)).unwrap(),
            before
        );
        assert_eq!(fs::read_dir(&templates).unwrap().count(), 1);

        fs::write(&manifest, text).unwrap();
        let again = save_template(&from, &templates, "house", "Second", true, false).unwrap();
        assert_eq!(again, id);
        assert_eq!(list(&templates).last().unwrap().description, "Second");
        assert_eq!(fs::read_dir(&templates).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_document_started_from_another_file_makes_a_template_all_the_same() {
        let dir = temp("renamed");
        let templates = dir.join("templates");
        let doc = dir.join("doc");
        create(&doc, "report", &templates).unwrap();
        // Its settings still name the old one.
        fs::rename(doc.join(MAIN_FILE), doc.join("report.typ")).unwrap();
        let from = Location::find(&doc.join("report.typ")).unwrap();
        for (name, blank) in [("Whole", false), ("Blank", true)] {
            let id = save_template(&from, &templates, name, "", false, blank).unwrap();
            let made = create(&dir.join(name), &id, &templates).unwrap();
            assert_eq!(made.main, "report.typ", "{name}");
        }
        assert_eq!(
            starting_from("# Mine\nmain = 'a.typ' # here\n[editor]\n", "b.typ"),
            "# Mine\nmain = \"b.typ\" # here\n[editor]\n"
        );
        assert_eq!(
            starting_from("[editor]\nmain = 1\n", "b.typ"),
            "main = \"b.typ\"\n[editor]\nmain = 1\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_blank_template_takes_the_files_its_layout_uses() {
        let dir = temp("uses");
        let templates = dir.join("templates");
        let doc = dir.join("doc");
        create(&doc, "report", &templates).unwrap();
        // Opened by its own name, beside another Typst file and no main.typ.
        let text = fs::read_to_string(doc.join(MAIN_FILE)).unwrap();
        fs::remove_file(doc.join(MAIN_FILE)).unwrap();
        fs::remove_file(doc.join(SETTINGS_FILE)).unwrap();
        fs::create_dir_all(doc.join("assets")).unwrap();
        for file in ["logo.svg", "photo.svg"] {
            fs::write(
                doc.join("assets").join(file),
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>"#,
            )
            .unwrap();
        }
        fs::write(
            doc.join("macros.typ"),
            "#import \"more/deep.typ\": deep\n#let logo = image(\"assets/logo.svg\")\n",
        )
        .unwrap();
        fs::create_dir_all(doc.join("more")).unwrap();
        fs::write(doc.join("more/deep.typ"), "#let deep = 1\n").unwrap();
        fs::write(
            doc.join("report.typ"),
            format!("#import \"macros.typ\": *\n{text}\n#image(\"assets/photo.svg\")\n"),
        )
        .unwrap();
        let from = Location::find(&doc.join("report.typ")).unwrap();
        assert_eq!(from.main, "report.typ");

        let id = save_template(&from, &templates, "House", "", false, true).unwrap();
        let next = dir.join("Next");
        let made = create(&next, &id, &templates).unwrap();
        assert_eq!(made.main, "report.typ");
        assert!(next.join("assets/logo.svg").is_file());
        assert!(next.join("more/deep.typ").is_file());
        assert!(!next.join("assets/photo.svg").exists(), "a picture went in");
        let mut compiler = Compiler::open(&made).unwrap();
        let drawn = compiler.compile(&Default::default());
        assert!(drawn.pages.is_some(), "{:?}", drawn.diagnostics);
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
        let source = Location::find(&source).unwrap();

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
        assert!(text.contains("\n#title[Annual report \\#2]\n"), "{text}");
        assert!(!text.contains("Untitled"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }
}
