// SPDX-License-Identifier: AGPL-3.0-or-later
//! Another template for the open document (#368). `quoin-source` works out
//! where the writing goes; this module swaps the template's files under it,
//! tries the result, and keeps what was there so it can be put back.
//!
//! Nothing is written until all of it is known, and all of it goes back
//! when a file cannot be written or the pages no longer come out.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use quoin_compile::{Compiler, Location, Settings};
use quoin_source::{Config, Document, STYLES_FILE, Stays, Switch, names_in, styles_joined};
use serde::Serialize;
use tauri::{AppHandle, Runtime, WebviewWindow};

use crate::document::{
    SETTINGS_FILE, TEMPLATE_MANIFEST, editor_config, inside, list_files, write_atomic,
};
use crate::starters::{self, SHIPPED, TEMPLATE_FOLDER};
use crate::versions;

const LIBRARY: &str = "template/lib.typ";

/// A file as it was and as it is, or nothing where there is none.
struct Swapped {
    path: String,
    was: Option<Vec<u8>>,
    is: Option<Vec<u8>>,
}

/// What a change of template did, to be undone. Forgotten when Quoin closes:
/// the versions of the document go back further.
type Done = Vec<Swapped>;

/// The last change in each window, with the folder it was made in.
#[derive(Default)]
pub struct LastSwaps(Mutex<HashMap<String, (PathBuf, Done)>>);

impl LastSwaps {
    /// Forgets a closed window's.
    pub fn forget(&self, label: &str) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(label);
    }
}

/// What the page is told.
#[derive(Debug, Serialize)]
pub struct Reread {
    /// Every file that is not as it was.
    pub files: Vec<String>,
}

/// A template to go to.
struct Goal {
    /// Its files under `template/`.
    files: Vec<(String, Vec<u8>)>,
    main: Document,
    /// Where the person keeps it, when it is their own.
    own: Option<PathBuf>,
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn goal(id: &str, templates: &Path) -> Result<Goal, String> {
    if let Some(shipped) = SHIPPED.iter().find(|s| s.id == id) {
        let mut config = Config::default();
        if let Some(package) = &shipped.template {
            config
                .add_declarations(package.manifest)
                .map_err(|e| e.0.clone())?;
        }
        let ours = shipped.files().into_iter();
        return Ok(Goal {
            files: ours
                .filter(|(path, _)| path.starts_with(TEMPLATE_FOLDER))
                .map(|(path, text)| (path, text.as_bytes().to_vec()))
                .collect(),
            main: Document::open(shipped.main, config),
            own: None,
        });
    }
    let (_, from) = starters::own_templates(templates)
        .into_iter()
        .find(|(info, _)| info.id == id)
        .ok_or("That template is not there any more.")?;
    let location = Location::find(&from).map_err(|e| e.to_string())?;
    // One saved with its writing has that taken out: this document has its own.
    let main = Document::open(starters::emptied(&location)?, editor_config(&from));
    let mut files = Vec::new();
    for path in list_files(&from) {
        if path.starts_with("template/") {
            let bytes = fs::read(from.join(&path)).map_err(crate::words::words)?;
            files.push((path, bytes));
        }
    }
    Ok(Goal {
        files,
        main,
        own: Some(from),
    })
}

/// What the main files of the shipped templates come with, which nobody
/// wrote. The person's own may have been saved with writing in them.
fn sketches() -> HashSet<String> {
    let shipped = SHIPPED.iter().filter_map(|s| {
        let mut config = Config::default();
        config
            .add_declarations(s.template.as_ref()?.manifest)
            .ok()?;
        Some(Document::open(s.main, config).sketch())
    });
    shipped.flatten().collect()
}

fn why_it_stays(why: Stays) -> String {
    match why {
        Stays::NoSlots => {
            "That template does not say where the writing goes, so a document cannot move to it. Nothing was changed.".into()
        }
        Stays::LaidOut(name) => format!(
            "“{name}” lays this document out and is given some of its words, such as the title. Move those onto the page first. Nothing was changed."
        ),
        Stays::Uses(name) => format!(
            "This document uses “{name}”, which only its template now has. Take it out first. Nothing was changed."
        ),
    }
}

/// `settings` with `fonts` among the folders of fonts, or nothing when they
/// are all there or it cannot be read.
fn with_fonts(settings: &str, fonts: &[String]) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Named {
        fonts: Option<toml::Spanned<Vec<String>>>,
    }
    let named: Named = toml::from_str(settings).ok()?;
    let mut all = named
        .fonts
        .as_ref()
        .map_or(Vec::new(), |f| f.get_ref().clone());
    let before = all.len();
    for font in fonts {
        if !all.contains(font) {
            all.push(font.clone());
        }
    }
    if all.len() == before {
        return None;
    }
    let list = toml::Value::from(all).to_string();
    Some(match named.fonts {
        Some(old) => {
            let old = old.span();
            format!("{}{list}{}", &settings[..old.start], &settings[old.end..])
        }
        None => format!("fonts = {list}\n{settings}"),
    })
}

/// Everything that a change to the template `id` comes to. Only reads.
fn work_out(root: &Path, id: &str, templates: &Path) -> Result<Done, String> {
    let goal = goal(id, templates)?;
    let main = Location::find(root).map_err(|e| e.to_string())?.main;
    let here = list_files(root);
    let had: Vec<&String> = here.iter().filter(|f| f.starts_with("template/")).collect();
    if !had.is_empty() && !here.iter().any(|f| f == TEMPLATE_MANIFEST) {
        return Err("This document’s folder has a folder called “template” that is not a Quoin template. Give it another name first. Nothing was changed.".into());
    }
    let read = |path: &str| fs::read_to_string(inside(root, path)?).map_err(crate::words::words);
    let library = |files: &[(String, Vec<u8>)]| {
        let file = files.iter().find(|(path, _)| path == LIBRARY);
        file.map_or(String::new(), |(_, bytes)| text_of(bytes))
    };
    let old = if had.is_empty() {
        String::new()
    } else {
        read(LIBRARY).unwrap_or_default()
    };
    let new = library(&goal.files);
    let names = names_in(&new);
    let mut gone = names_in(&old);
    gone.retain(|n| !names.contains(n));
    let switch = Switch {
        gone,
        sketch: sketches(),
        contents: new.contains("outline("),
    };
    let config = editor_config(root);

    let mut now: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    let doc = Document::open(read(&main)?, config.clone());
    let text = doc.in_template(&goal.main, &switch).map_err(why_it_stays)?;
    now.push((main.clone(), Some(text.into_bytes())));
    for file in &here {
        let chapter = file.ends_with(".typ") && *file != main && !file.starts_with("template/");
        if !chapter || switch.gone.is_empty() {
            continue;
        }
        let was = read(file)?;
        let text = Document::open(was.as_str(), config.clone())
            .without_styles(&switch.gone)
            .map_err(|name| why_it_stays(Stays::Uses(name)))?;
        if text != was {
            now.push((file.clone(), Some(text.into_bytes())));
        }
    }
    for file in had {
        if !goal.files.iter().any(|(path, _)| path == file) {
            now.push((file.clone(), None));
        }
    }
    if let Some(own) = &goal.own {
        let theirs = fs::read_to_string(own.join(STYLES_FILE)).ok();
        if let (Some(theirs), Ok(mine)) = (theirs, read(STYLES_FILE)) {
            let text = styles_joined(&mine, &theirs);
            now.push((STYLES_FILE.into(), Some(text.into_bytes())));
        }
        let fonts = Settings::read(own).map_or_else(|_| Vec::new(), |s| s.font_folders());
        for file in list_files(own) {
            let font = fonts.iter().any(|f| Path::new(&file).starts_with(f));
            if font && !here.contains(&file) {
                let bytes = fs::read(own.join(&file)).map_err(crate::words::words)?;
                now.push((file, Some(bytes)));
            }
        }
        let settings = read(SETTINGS_FILE).unwrap_or_default();
        if let Some(text) = with_fonts(&settings, &fonts) {
            now.push((SETTINGS_FILE.into(), Some(text.into_bytes())));
        }
        // Its own logo and the like, named from the template's files.
        for file in starters::named_by(own, &goal.files, goal.main.source())? {
            let there = here.contains(&file) || now.iter().any(|(path, _)| *path == file);
            if !there {
                let bytes = fs::read(own.join(&file)).map_err(crate::words::words)?;
                now.push((file, Some(bytes)));
            }
        }
    }
    now.extend(goal.files.into_iter().map(|(p, b)| (p, Some(b))));

    let mut done = Vec::new();
    for (path, is) in now {
        let was = match fs::read(inside(root, &path)?) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(crate::words::words(e)),
        };
        if was != is {
            done.push(Swapped { path, was, is });
        }
    }
    Ok(done)
}

/// Writes each file as `to` has it.
fn write(
    root: &Path,
    files: &[Swapped],
    to: fn(&Swapped) -> &Option<Vec<u8>>,
) -> Result<(), String> {
    for file in files {
        let path = inside(root, &file.path)?;
        match to(file) {
            Some(bytes) => write_atomic(&path, bytes),
            None => match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => {
                    // The folder goes with its last file.
                    let folder = path.parent().filter(|p| *p != root);
                    folder.map(fs::remove_dir);
                    Ok(())
                }
            },
        }
        .map_err(crate::words::words)?;
    }
    Ok(())
}

/// What the pages say `??` for when a heading has no number to say.
const NO_NUMBER: &str = "has no number";

/// What is wrong with the document in `root`, or nothing when its pages
/// come out with a number for each reference.
fn trouble(root: &Path) -> Option<String> {
    let opened = Location::find(root).map_err(|e| e.to_string());
    let compiler = opened.and_then(|l| Compiler::open(&l).map_err(|e| e.to_string()));
    let done = match compiler {
        Ok(mut compiler) => compiler.compile(&HashSet::new()),
        Err(why) => return Some(why),
    };
    let mut said = done.diagnostics.into_iter();
    if done.pages.is_some() {
        let bare = said.find(|d| d.message.contains(NO_NUMBER));
        return bare.map(|d| d.message);
    }
    Some(
        said.next()
            .map_or("The pages do not come out.".into(), |d| d.message),
    )
}

/// Puts the document in `root` in the template `id`.
fn change(root: &Path, id: &str, templates: &Path) -> Result<Done, String> {
    let mut done = work_out(root, id, templates)?;
    let back = |done: &Done, why: String| match write(root, done, |f| &f.was) {
        Ok(()) => why,
        Err(also) => format!("{why} Some files could not be put back: {also}"),
    };
    if let Err(why) = write(root, &done, |f| &f.is) {
        return Err(back(&done, format!("{why} Nothing was changed.")));
    }
    let Some(why) = trouble(root) else {
        return Ok(done);
    };
    // A reference to a heading needs what the old template may have given.
    let main = Location::find(root).map_err(|e| e.to_string())?.main;
    if why.contains(NO_NUMBER)
        && let Some(file) = done.iter_mut().find(|f| f.path == main)
        && let Some(is) = &file.is
    {
        let mut doc = Document::open(text_of(is), editor_config(root));
        let ready = doc.ready_references("heading");
        if ready.is_some_and(|p| doc.apply_locked(&p).is_ok()) {
            file.is = Some(doc.source().as_bytes().to_vec());
            if write(root, std::slice::from_ref(file), |f| &f.is).is_ok() && trouble(root).is_none()
            {
                return Ok(done);
            }
        }
    }
    let sorry = back(
        &done,
        format!(
            "The pages would not come out in that template: {}. The document is as it was.",
            why.trim_end_matches('.')
        ),
    );
    // A document that had mistakes before may still move.
    if trouble(root).is_none() {
        return Err(sorry);
    }
    write(root, &done, |f| &f.is).map_err(|why| back(&done, why))?;
    Ok(done)
}

/// Undoes `done`, unless something was written since.
fn put_back(root: &Path, done: &Done) -> Result<(), String> {
    for file in done {
        if fs::read(inside(root, &file.path)?).ok() != file.is {
            return Err(format!(
                "{} has changed since, and putting the old template back would lose that. Change the template again instead, or go back to an earlier version.",
                file.path
            ));
        }
    }
    write(root, done, |f| &f.was)
}

fn told(done: &Done) -> Reread {
    Reread {
        files: done.iter().map(|f| f.path.clone()).collect(),
    }
}

/// Puts the open document in another template. The interface has saved its
/// text before it asks.
#[tauri::command]
pub async fn change_template<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    swaps: tauri::State<'_, LastSwaps>,
    id: String,
    author: String,
) -> Result<Reread, String> {
    let templates = starters::folder(&app)?;
    let shared = versions::shared_folders(&app);
    let done = versions::on_folder(&window, move |root| {
        let _turn = versions::one_at_a_time();
        if versions::holds_everything(root, &shared) {
            return Err("This document sits loose among your other files, and a template needs a folder. Choose Save As to give it a folder of its own first.".into());
        }
        // Where versions are kept, there is one from before. One that cannot
        // be saved is no reason to stop, since the change can be undone.
        if let Ok(kept) = versions::kept_to_change(root, &shared) {
            let _ = kept.save("Before another template", &author);
        }
        change(root, &id, &templates).map(|done| (root.to_path_buf(), done))
    })
    .await
    .map(|(root, done)| {
        let all = told(&done);
        let mut last = swaps.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.insert(window.label().to_string(), (root, done));
        all
    });
    versions::read_changed(&window, done, |d| &d.files)
}

/// Undoes the last change of template in this window.
#[tauri::command]
pub async fn put_template_back<R: Runtime>(
    window: WebviewWindow<R>,
    swaps: tauri::State<'_, LastSwaps>,
) -> Result<Reread, String> {
    let label = window.label().to_string();
    let mine = swaps
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&label);
    let (place, last) = mine.ok_or("There is no change of template to undo.")?;
    let done = versions::on_folder(&window, move |root| {
        let _turn = versions::one_at_a_time();
        if root != place {
            return Err("That was another document.".to_string());
        }
        put_back(root, &last).map(|()| told(&last))
    })
    .await;
    versions::read_changed(&window, done, |d| &d.files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starters::{create, save_template};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quoin-swap-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn all_files(root: &Path) -> Vec<(String, Vec<u8>)> {
        let files = list_files(root).into_iter();
        files
            .map(|f| (f.clone(), fs::read(root.join(f)).unwrap()))
            .collect()
    }

    const WRITTEN: &str = "#set text(lang: \"en\", region: \"gb\")\n#set page(header: [Draft])\n#set heading(numbering: none)\n\n#title[The north wall]\n\n= Summary\n\nIt leaks.\n\n= What we saw <saw>\n\nSee #ref(<saw>).\n\n#set page(flipped: true)\n\nWide.\n\n#set page(flipped: false)\n\n#include \"chapters/one.typ\"\n";

    #[test]
    fn a_plain_document_goes_to_every_template_and_back() {
        let work = temp("every");
        let none = work.join("none");
        for shipped in SHIPPED.iter().filter(|s| s.template.is_some()) {
            let root = work.join(shipped.id);
            create(&root, "plain", &none).unwrap();
            fs::create_dir_all(root.join("chapters")).unwrap();
            fs::write(root.join("main.typ"), WRITTEN).unwrap();
            fs::write(root.join("chapters/one.typ"), "= Costs\n\nToo much.\n").unwrap();
            let before = all_files(&root);
            // Without a number for headings the reference has none to say.
            assert!(trouble(&root).is_some());
            let done = change(&root, shipped.id, &none).unwrap();
            assert!(trouble(&root).is_none(), "{}", shipped.id);
            let text = fs::read_to_string(root.join("main.typ")).unwrap();
            assert!(text.contains("The north wall"), "{text}");
            assert!(root.join("template/kit.typ").is_file());
            put_back(&root, &done).unwrap();
            assert_eq!(all_files(&root), before, "{}", shipped.id);
            assert!(!root.join("template").exists());
        }
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn a_change_that_was_written_on_is_not_undone() {
        let work = temp("since");
        let root = work.join("Report");
        create(&root, "report", &work).unwrap();
        let done = change(&root, "briefing", &work).unwrap();
        let main = root.join("main.typ");
        let text = fs::read_to_string(&main).unwrap() + "\nMore.\n";
        fs::write(&main, &text).unwrap();
        assert!(
            put_back(&root, &done)
                .unwrap_err()
                .starts_with("main.typ has")
        );
        assert_eq!(fs::read_to_string(&main).unwrap(), text);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn an_own_template_brings_its_logo_styles_and_fonts() {
        let work = temp("own");
        let templates = work.join("templates");
        let house = work.join("House");
        create(&house, "report", &templates).unwrap();
        let logo = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>";
        fs::write(house.join("logo.svg"), logo).unwrap();
        fs::write(house.join("mine.svg"), logo).unwrap();
        fs::create_dir_all(house.join("fonts")).unwrap();
        fs::write(house.join("fonts/House.txt"), "a licence").unwrap();
        let settings = fs::read_to_string(house.join(SETTINGS_FILE)).unwrap();
        fs::write(
            house.join(SETTINGS_FILE),
            settings.replace("# fonts = ", "fonts = "),
        )
        .unwrap();
        let styles = "#let term(body) = strong(body)\n#let aside(body) = block(body)\n";
        fs::write(house.join(STYLES_FILE), styles).unwrap();
        let text = fs::read_to_string(house.join("main.typ")).unwrap();
        let text = text
            .replace(
                "#show: report",
                "#import \"/quoin-styles.typ\": term, aside\n#set page(header: image(\"logo.svg\"))\n#show: report",
            )
            .replace(
                "#slot(\"title\")\n",
                "#slot(\"title\")\n\nOld words #image(\"mine.svg\")\n",
            );
        fs::write(house.join("main.typ"), text).unwrap();
        let from = Location::find(&house).unwrap();
        let id = save_template(&from, &templates, "House", "", false, false).unwrap();

        let root = work.join("Notes");
        create(&root, "plain", &templates).unwrap();
        fs::write(root.join(STYLES_FILE), "#let term(body) = emph(body)\n").unwrap();
        fs::write(
            root.join("main.typ"),
            "#import \"/quoin-styles.typ\": term\n\n#title[Tides]\n\nA #term[neap].\n",
        )
        .unwrap();
        let before = all_files(&root);
        let done = change(&root, &id, &templates).unwrap();
        assert!(trouble(&root).is_none());
        let text = fs::read_to_string(root.join("main.typ")).unwrap();
        assert!(!text.contains("Old words"), "{text}");
        assert!(text.contains("#slot(\"title\")\n\nTides\n"), "{text}");
        assert!(root.join("logo.svg").is_file() && !root.join("mine.svg").exists());
        assert!(root.join("fonts/House.txt").is_file());
        let settings = Settings::read(&root).unwrap();
        assert_eq!(settings.font_folders(), ["fonts"]);
        let styles = fs::read_to_string(root.join(STYLES_FILE)).unwrap();
        assert!(styles.contains("term(body) = emph") && styles.contains("#let aside"));
        assert_eq!(styles.matches("#let term").count(), 1);
        put_back(&root, &done).unwrap();
        assert_eq!(all_files(&root), before);
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn a_change_that_would_stop_the_pages_is_not_made() {
        let work = temp("stops");
        let root = work.join("Report");
        create(&root, "report", &work).unwrap();
        // A picture that only the old template has.
        let logo = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>";
        fs::write(root.join("template/logo.svg"), logo).unwrap();
        let main = root.join("main.typ");
        let text = fs::read_to_string(&main).unwrap() + "\n#image(\"template/logo.svg\")\n";
        fs::write(&main, text).unwrap();
        let before = all_files(&root);
        let why = change(&root, "letter", &work).err().unwrap();
        assert!(why.contains("The document is as it was."), "{why}");
        assert_eq!(all_files(&root), before);
        // A folder of that name with other things in it is not touched.
        let plain = work.join("Plain");
        create(&plain, "plain", &work).unwrap();
        fs::create_dir_all(plain.join("template")).unwrap();
        fs::write(plain.join("template/notes.md"), "mine").unwrap();
        assert!(change(&plain, "letter", &work).is_err());
        assert_eq!(
            fs::read_to_string(plain.join("template/notes.md")).unwrap(),
            "mine"
        );
        let _ = fs::remove_dir_all(work);
    }

    #[test]
    fn the_templates_that_a_document_can_move_to_are_marked() {
        let list = starters::list(Path::new("/nowhere"));
        let not: Vec<_> = list.iter().filter(|s| !s.slots).map(|s| &s.id).collect();
        assert_eq!(not, ["plain"]);
    }
}
