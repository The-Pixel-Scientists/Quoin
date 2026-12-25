// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document as one file, for sending to somebody (issue #279): an ordinary
//! zip of its folder with a name that ends in `.quoin`. The folder stays the
//! real document. Opening such a file unpacks it into a folder of its own.
//!
//! What goes in is what the document is made of, as Typst reads it. Files
//! that only happen to be in the folder, comments and versions stay out
//! unless the person says so.
//!
//! One that comes in may have been made by anybody, so it is unpacked only
//! into an empty folder, no name in it may lead out of there, and nothing in
//! it is a setting for git.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE, MadeOf, SETTINGS_FILE, Settings, leads_away};
use quoin_versions::Versions;
use serde::{Deserialize, Serialize};
use tauri::{Runtime, WebviewWindow};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::document::{self, Documents, Open, inside};
use crate::import::COMMENTS_FILE;
use crate::starters::{STARTER_SETTINGS, ensure_empty};
use crate::words::words;

/// What the name of such a file ends in.
pub const EXTENSION: &str = "quoin";

/// Files that go with one beside them that the document is made of: what
/// says how a template is used, which Typst itself never reads.
const BESIDE: &[&str] = &["typst.toml", "look.toml"];

/// Quoin's own files that belong to the document and not to its writer.
const OWN: &[&str] = &[".quoin/words.txt", document::DOCUMENT_PRESETS];

/// Where the document's versions are.
const VERSIONS: &str = ".git";
const VERSIONS_IN: &[&str] = &[
    ".git/HEAD",
    ".git/packed-refs",
    ".git/refs/heads/",
    ".git/refs/tags/",
    ".git/objects/",
];

/// How much one may open out to, and to how many files.
const MOST: u64 = 2 << 30;
const MOST_FILES: usize = 100_000;

/// What there is to send, for the person to choose from.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    /// How many files the document is made of.
    files: usize,
    /// Whether that is all of them, as Quoin cannot tell which it needs while
    /// the document has errors.
    unsure: bool,
    /// The other files in its folder.
    others: Vec<String>,
    /// Whether it has versions that can go too.
    versions: bool,
    /// Fonts in it that are on this computer only.
    fonts: Vec<String>,
    /// Packages it uses that are on this computer only.
    packages: Vec<String>,
}

/// What the person chose to send as well.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub struct With {
    comments: bool,
    others: bool,
    versions: bool,
}

/// The files under `folder`, which is in `root` or is all of it when empty,
/// by their names from there. A link counts as what it leads to, as it does
/// for Typst. Hidden ones are left out.
fn under(root: &Path, folder: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ahead = vec![folder.to_owned()];
    // A link may lead back to a folder it is in.
    let mut seen = BTreeSet::new();
    while let Some(at) = ahead.pop() {
        let path = root.join(&at);
        let new = fs::canonicalize(&path).is_ok_and(|p| seen.insert(p));
        let Some(entries) = fs::read_dir(path).ok().filter(|_| new) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || out.len() >= MOST_FILES {
                continue;
            }
            let name = match &at[..] {
                "" => name,
                at => format!("{at}/{name}"),
            };
            match fs::metadata(entry.path()) {
                Ok(what) if what.is_dir() => ahead.push(name),
                Ok(what) if what.is_file() => out.push(name),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// A folder as `quoin.toml` names it, `./type/`, the way files are named.
fn folder_name(written: &str) -> String {
    let parts = written.split(['/', '\\']);
    let parts: Vec<&str> = parts.filter(|p| !matches!(*p, "" | ".")).collect();
    parts.join("/")
}

/// Whether a file in a folder of fonts goes: a font, or its licence.
fn with_fonts(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    [".ttf", ".otf", ".ttc", ".otc"]
        .iter()
        .any(|e| name.ends_with(e))
        || ["licen", "ofl", "copying"].iter().any(|l| name.contains(l))
}

/// Whether `name` is a part of the versions that holds them, and not a
/// setting, a script or a note of where the computer keeps them.
fn holds_versions(name: &str) -> bool {
    let Some(name) = name.strip_prefix(".git/") else {
        return false;
    };
    matches!(name, "HEAD" | "packed-refs")
        || ["refs/heads/", "refs/tags/"]
            .iter()
            .any(|p| name.starts_with(p))
        || name
            .strip_prefix("objects/")
            .is_some_and(|n| !n.starts_with("info/") && n.split('/').count() == 2)
}

/// Whether the document keeps versions of its own, all in its folder.
fn has_versions(root: &Path) -> bool {
    let own = root.join(VERSIONS);
    own.is_dir()
        && !own.join("objects/info/alternates").exists()
        && Versions::open(root).is_ok_and(|v| {
            v.is_some_and(|v| {
                v.larger_folder().is_none() && v.list(None, 1).is_ok_and(|l| !l.versions.is_empty())
            })
        })
}

/// The files the document is made of, and what else there is.
fn contents(open: &Open) -> (Vec<String>, Contents) {
    let root = &open.location.root;
    let all = document::list_files(root);
    let made = open.compiler.made_of();
    let unsure = made.is_none();
    let made = made.unwrap_or_else(|| MadeOf {
        files: under(root, ""),
        ..MadeOf::default()
    });
    let mut files: BTreeSet<String> = made.files.into_iter().collect();
    // What was typed and is not saved yet may be of a file nothing uses.
    files.insert(open.location.main.clone());
    let folders: BTreeSet<&str> = files
        .iter()
        .map(|f| f.rsplit_once('/').map_or("", |(folder, _)| folder))
        .collect();
    let mut with: Vec<String> = vec![SETTINGS_FILE.into()];
    for folder in folders {
        let near = BESIDE.iter().map(|name| match folder {
            "" => (*name).to_owned(),
            _ => format!("{folder}/{name}"),
        });
        with.extend(near);
    }
    let settings = Settings::read(root).unwrap_or_default();
    let folders = settings.font_folders();
    let fonts = folders.iter().flat_map(|f| under(root, &folder_name(f)));
    with.extend(fonts.filter(|f| with_fonts(f)));
    for own in OWN {
        match root.join(own).is_dir() {
            true => with.extend(under(root, own)),
            false => with.push((*own).into()),
        }
    }
    files.extend(with.into_iter().filter(|f| root.join(f).is_file()));
    files.retain(|f| !leads_away(root, &root.join(f)));
    let one_file = |f: &String| f.ends_with(&format!(".{EXTENSION}"));
    files.retain(|f| !one_file(f));
    let others = all
        .into_iter()
        .filter(|f| !files.contains(f) && !one_file(f));
    let contents = Contents {
        files: files.len(),
        unsure,
        others: others.collect(),
        versions: has_versions(root),
        fonts: made.fonts,
        packages: made.packages,
    };
    (files.into_iter().collect(), contents)
}

/// Writes the document to `out` as one file.
fn pack(open: &Open, with: With, out: impl Write + Seek) -> Result<(), String> {
    let Location { root, main } = &open.location;
    let (mut files, contents) = contents(open);
    if with.others {
        files.extend(contents.others);
    }
    if with.comments && root.join(COMMENTS_FILE).is_file() {
        files.push(COMMENTS_FILE.into());
    }
    if with.versions && contents.versions {
        for at in VERSIONS_IN {
            let these = match at.strip_suffix('/') {
                Some(folder) => under(root, folder),
                None => vec![(*at).to_owned()],
            };
            let held = |f: &String| holds_versions(f) && root.join(f).is_file();
            files.extend(these.into_iter().filter(held));
        }
    }
    // What the pages may not show is not sent either.
    files.retain(|f| !leads_away(root, &root.join(f)));
    let folder = open.name();
    let mut zip = ZipWriter::new(out);
    let failed = |e: zip::result::ZipError| words(io::Error::from(e));
    let start = |zip: &mut ZipWriter<_>, name: &str| {
        let options = SimpleFileOptions::default().large_file(false);
        zip.start_file(format!("{folder}/{name}"), options)
            .map_err(failed)
    };
    // One that starts from another file than usual says so, for it will be
    // opened as a folder.
    let settings = Settings::read(root).map(|s| s.main);
    let says = (main != MAIN_FILE && matches!(settings, Ok(None))).then(|| {
        let main = serde_json::to_string(main).unwrap_or_default();
        match quoin_compile::read_text(root, SETTINGS_FILE) {
            Ok(text) => format!("main = {main}\n{text}"),
            Err(_) => STARTER_SETTINGS.replace("\"main.typ\"", &main),
        }
    });
    if let Some(text) = &says {
        files.retain(|f| f != SETTINGS_FILE);
        start(&mut zip, SETTINGS_FILE)?;
        zip.write_all(text.as_bytes()).map_err(words)?;
    }
    for name in files {
        start(&mut zip, &name)?;
        match open.compiler.unsaved(&name) {
            Some(text) => zip.write_all(text.as_bytes()),
            None => File::open(root.join(&name))
                .and_then(|mut f| io::copy(&mut f, &mut zip))
                .map(drop),
        }
        .map_err(|e| format!("{name} could not be read: {}", words(e)))?;
    }
    zip.finish()
        .and_then(|mut out| Ok(out.flush()?))
        .map_err(failed)
}

const DAMAGED: &str = "This file is damaged, or it is not a document from Quoin.";

/// Unpacks `file` into `folder`, which may exist only if it is empty, and
/// finds the document there. When anything is wrong nothing stays behind.
pub fn unpack(file: impl Read + Seek, folder: &Path) -> Result<Location, String> {
    ensure_empty(folder)?;
    let made = !folder.exists();
    let unpacked = write(file, folder);
    if unpacked.is_err() {
        if made {
            let _ = fs::remove_dir_all(folder);
        } else {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let _ = match entry.file_type().is_ok_and(|t| t.is_dir()) {
                    true => fs::remove_dir_all(path),
                    false => fs::remove_file(path),
                };
            }
        }
    }
    unpacked
}

/// Whether `name`, from inside one that came in, is a file that may be made.
fn allowed(name: &str) -> bool {
    let git = |part: &str| {
        // The older disks of a Mac take a name with signs in it that nobody
        // sees for the name without them.
        let unseen = |c: char| matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
        let part = part.replace(unseen, "").to_ascii_lowercase();
        // Windows knows a folder by a short name too.
        part.trim_end_matches(['.', ' ']) == ".git" || part.starts_with("git~")
    };
    holds_versions(name) || !name.split('/').any(git)
}

fn write(file: impl Read + Seek, folder: &Path) -> Result<Location, String> {
    let mut zip = ZipArchive::new(file).map_err(|_| DAMAGED)?;
    let mut names = Vec::new();
    let mut size = 0_u64;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|_| DAMAGED)?;
        size = size.saturating_add(entry.size());
        if entry.is_file() {
            names.push((i, entry.name().map_err(|_| DAMAGED)?.into_owned()));
        }
    }
    if size > MOST || names.len() > MOST_FILES {
        return Err("This file opens out to more than Quoin will unpack. Unzip it yourself if you trust whoever sent it, and open the folder.".into());
    }
    // Quoin puts everything in one folder. Zipped again by hand it may not be.
    let whole = names.iter().all(|(_, n)| n.contains('/'));
    fs::create_dir_all(folder).map_err(words)?;
    for (i, name) in names {
        let name = match name.split_once('/') {
            Some((_, rest)) if whole => rest,
            _ => &name,
        };
        if name.contains(['\\', '\0']) || cfg!(windows) && name.contains(':') {
            return Err(DAMAGED.into());
        }
        let path = inside(folder, name).map_err(|_| DAMAGED)?;
        if !allowed(name) {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(words)?;
        }
        let mut entry = zip.by_index(i).map_err(|_| DAMAGED)?;
        let size = entry.size();
        let mut to = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(words)?;
        // No more than it says there is.
        let written = io::copy(&mut (&mut entry).take(size + 1), &mut to);
        match written {
            Ok(n) if n == size => {}
            Ok(_) => return Err(DAMAGED.into()),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return Err(DAMAGED.into()),
            Err(e) => return Err(words(e)),
        }
    }
    let there = folder.join(VERSIONS);
    if there.is_dir() && Versions::adopt(folder).is_err() {
        // The document is worth more than its versions.
        fs::remove_dir_all(there).map_err(words)?;
    }
    Location::find(folder).map_err(|_| "There is no document in this file.".into())
}

/// Whether `path` names a document sent as one file.
pub fn is_parcel(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// What there is to send of the open document.
#[tauri::command]
pub async fn parcel_contents<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Contents, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(contents(&open).1)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes the open document to `path`, a path the person chose, as one file.
#[tauri::command]
pub async fn send_parcel<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    made: tauri::State<'_, crate::files::Files>,
    path: PathBuf,
    with: With,
) -> Result<(), String> {
    let open = documents.get(window.label())?;
    let goes = path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        let root = &open.location.root;
        crate::words::there(root).map_err(words)?;
        // Beside where it goes, so that a file already there stays whole
        // until the new one is.
        let beside = path.parent().unwrap_or(Path::new("."));
        let mut file = tempfile::Builder::new()
            .prefix(".quoin-")
            .tempfile_in(beside)
            .map_err(words)?;
        pack(&open, with, BufWriter::new(file.as_file_mut()))?;
        #[cfg(unix)]
        {
            // As other new files are, and not for this person alone.
            use std::os::unix::fs::PermissionsExt;
            let _ = file
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o644));
        }
        file.persist(&path).map(drop).map_err(|e| words(e.error))
    })
    .await
    .map_err(|e| e.to_string())?
    .inspect(|()| made.note_made(&[goes]))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// A document with a file it uses, one it does not, a comment and a
    /// version.
    fn document(root: &Path) {
        for (name, text) in [
            (
                "main.typ",
                "#import \"template/lib.typ\": look\n#show: look\n\n#include \"chapters/one.typ\"\n\n#image(\"assets/a.svg\")\n",
            ),
            ("template/lib.typ", "#let look(body) = body\n"),
            ("template/look.toml", "[fonts]\n"),
            ("chapters/one.typ", "One.\n"),
            (
                "assets/a.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>",
            ),
            ("pay.csv", "Ada,1\n"),
            ("old/draft.typ", "Never send this.\n"),
            ("quoin.toml", "main = \"main.typ\"\n"),
            (".quoin/comments.json", "{}"),
            (".quoin/words.txt", "quoin\n"),
            (".quoin/zotero.json", "{}"),
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn packed(open: &Open, with: With) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        pack(open, with, &mut out).unwrap();
        out.into_inner()
    }

    fn names(bytes: &[u8]) -> Vec<String> {
        let zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        names.sort();
        names
    }

    /// A file as somebody might make it.
    fn zipped(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        Cursor::new(zip.finish().unwrap().into_inner())
    }

    #[test]
    fn a_document_goes_out_and_comes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Report");
        document(&root);
        let mut open = Open::for_test(&root);
        open.compiler
            .set_source("chapters/one.typ", "Not saved.\n")
            .unwrap();
        let all = contents(&open).1;
        assert_eq!(all.others, ["old/draft.typ", "pay.csv"]);
        assert_eq!((all.files, all.unsure, all.versions), (7, false, false));
        let bytes = packed(&open, With::default());
        assert_eq!(
            names(&bytes),
            [
                "Report/.quoin/words.txt",
                "Report/assets/a.svg",
                "Report/chapters/one.typ",
                "Report/main.typ",
                "Report/quoin.toml",
                "Report/template/lib.typ",
                "Report/template/look.toml",
            ]
        );
        let there = tmp.path().join("There");
        let location = unpack(Cursor::new(bytes), &there).unwrap();
        assert_eq!(location.main, "main.typ");
        let chapter = fs::read_to_string(there.join("chapters/one.typ")).unwrap();
        assert_eq!(chapter, "Not saved.\n");

        let more = With {
            comments: true,
            others: true,
            versions: true,
        };
        let more = names(&packed(&open, more));
        assert_eq!(more.len(), 10);
        assert!(more.contains(&"Report/.quoin/comments.json".into()));

        // With an error there is no telling what it needs.
        open.compiler.set_source("main.typ", "#nothing").unwrap();
        let all = contents(&open).1;
        assert!(all.unsure && all.others.is_empty(), "{all:?}");
    }

    #[test]
    fn fonts_beside_the_writing_bring_nothing_else_along() {
        for folder in [".", "./type/", "type"] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("Report");
            document(&root);
            Versions::start(&root).unwrap();
            let settings = format!("fonts = [\"{folder}\"]\n");
            fs::write(root.join("quoin.toml"), settings).unwrap();
            let place = root.join(folder);
            fs::create_dir_all(&place).unwrap();
            fs::write(place.join("Own.ttf"), "").unwrap();
            fs::write(place.join("OFL.txt"), "").unwrap();
            let open = Open::for_test(&root);
            let (files, all) = contents(&open);
            assert_eq!(all.others, ["old/draft.typ", "pay.csv"], "{files:?}");
            assert_eq!(files.iter().filter(|f| f.ends_with("Own.ttf")).count(), 1);
            assert!(files.iter().any(|f| f.ends_with("OFL.txt")));
            let hidden = |f: &&String| f.contains("/.git") || f.starts_with('.');
            let hidden: Vec<_> = files.iter().filter(hidden).collect();
            assert_eq!(hidden, [".quoin/words.txt"]);
            let everything = With {
                others: true,
                ..With::default()
            };
            let bytes = packed(&open, everything);
            unpack(Cursor::new(bytes), &tmp.path().join("There")).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn with_an_error_every_file_goes_that_is_not_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Report");
        document(&root);
        fs::create_dir(root.join("build")).unwrap();
        fs::write(root.join("build/map.svg"), "").unwrap();
        fs::write(root.join(".secret"), "").unwrap();
        fs::write(tmp.path().join("shared.bib"), "").unwrap();
        std::os::unix::fs::symlink(tmp.path().join("shared.bib"), root.join("refs.bib")).unwrap();
        // One that never ends.
        std::os::unix::fs::symlink(&root, root.join("again")).unwrap();
        let mut open = Open::for_test(&root);
        open.compiler.set_source("main.typ", "#nothing").unwrap();
        let (files, all) = contents(&open);
        assert!(all.unsure);
        for name in ["build/map.svg", "refs.bib", "pay.csv"] {
            assert!(files.iter().any(|f| f == name), "{files:?}");
        }
        assert!(
            !files
                .iter()
                .any(|f| f.contains("secret") || f.contains(".git"))
        );
        assert_eq!(all.files, files.len());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_something_private_sends_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Report");
        document(&root);
        let versions = Versions::start(&root).unwrap();
        versions.save("First", "Ada").unwrap().unwrap();
        let secret = tmp.path().join(".token");
        fs::write(&secret, "secret = \"words\"\n").unwrap();
        // The document starts from another file, and its settings do not say.
        fs::rename(root.join("main.typ"), root.join("report.typ")).unwrap();
        for name in [
            "quoin.toml",
            ".quoin/comments.json",
            ".quoin/words.txt",
            ".git/refs/heads/theirs",
            "pay.csv",
        ] {
            let _ = fs::remove_file(root.join(name));
            std::os::unix::fs::symlink(&secret, root.join(name)).unwrap();
        }
        let open = Open::for_test(&root.join("report.typ"));
        let everything = With {
            comments: true,
            others: true,
            versions: true,
        };
        let bytes = packed(&open, everything);
        let sent = names(&bytes);
        for name in ["comments", "words", "theirs", "pay"] {
            assert!(!sent.iter().any(|n| n.contains(name)), "{sent:?}");
        }
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        for name in sent {
            let mut held = Vec::new();
            let mut file = zip.by_name(&name).unwrap();
            io::Read::read_to_end(&mut file, &mut held).unwrap();
            assert!(!String::from_utf8_lossy(&held).contains("secret"), "{name}");
        }
    }

    #[test]
    fn versions_go_only_when_asked_for_and_without_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Report");
        document(&root);
        let versions = Versions::start(&root).unwrap();
        versions.save("First", "Ada").unwrap().unwrap();
        fs::write(root.join("chapters/one.typ"), "Two.\n").unwrap();
        versions.save("Second", "Ada").unwrap().unwrap();
        fs::write(root.join(".git/hooks-are-not-sent"), "").unwrap();
        let open = Open::for_test(&root);
        assert!(contents(&open).1.versions);
        assert!(
            !names(&packed(&open, With::default()))
                .iter()
                .any(|n| n.contains(".git"))
        );
        let with = With {
            versions: true,
            ..With::default()
        };
        let bytes = packed(&open, with);
        assert!(
            !names(&bytes)
                .iter()
                .any(|n| n.ends_with(".git/config") || n.contains("hooks"))
        );
        let there = tmp.path().join("There");
        unpack(Cursor::new(bytes), &there).unwrap();
        let versions = Versions::open(&there).unwrap().unwrap();
        let list = versions.list(None, 9).unwrap().versions;
        assert_eq!(list.len(), 2);
        // What did not come is the only change there is.
        let changes = versions.changes().unwrap();
        assert!(
            !changes.iter().any(|c| c.path.starts_with("chapters")),
            "{changes:?}"
        );
        versions.save("Third", "Ben").unwrap().unwrap();
    }

    #[test]
    fn one_that_starts_from_another_file_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Notes");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("notes.typ"), "#include \"more.typ\"\n").unwrap();
        fs::write(root.join("more.typ"), "More.\n").unwrap();
        for settings in [None, Some("fonts = [\"type\"]\n")] {
            if let Some(text) = settings {
                fs::write(root.join(SETTINGS_FILE), text).unwrap();
            }
            let location = Location {
                root: root.clone(),
                main: "notes.typ".into(),
            };
            let open = Open::at_for_test(location);
            let there = tempfile::tempdir().unwrap();
            let location = unpack(Cursor::new(packed(&open, With::default())), there.path());
            assert_eq!(location.unwrap().main, "notes.typ");
        }
    }

    #[test]
    fn a_file_from_a_stranger_stays_in_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("in");
        let main = ("Doc/main.typ", "Hello.\n");
        for bad in [
            "Doc/../../out.typ",
            "Doc//etc/out.typ",
            "Doc/..\\out.typ",
            "Doc/main.typ/",
        ] {
            let bad = zipped(&[main, (bad, "x")]);
            let done = unpack(bad, &folder);
            assert!(done.is_err() || folder.join("main.typ").is_file());
            assert!(!tmp.path().join("out.typ").exists());
            if done.is_err() {
                assert!(!folder.exists());
            }
            let _ = fs::remove_dir_all(&folder);
        }
        // Settings and scripts for git are left where they are.
        let git = zipped(&[
            main,
            ("Doc/.git/config", "x"),
            ("Doc/.git/hooks/post-checkout", "x"),
            ("Doc/sub/.GIT/config", "x"),
            ("Doc/git~1/config", "x"),
            ("Doc/.g\u{200c}it/config", "x"),
        ]);
        unpack(git, &folder).unwrap();
        let there: Vec<_> = fs::read_dir(&folder).unwrap().flatten().collect();
        assert_eq!(there.len(), 1, "{there:?}");
        // Never into a folder that has something in it.
        assert!(unpack(zipped(&[main]), &folder).is_err());
        assert!(folder.join("main.typ").is_file());

        let empty = tmp.path().join("empty");
        fs::create_dir(&empty).unwrap();
        assert!(unpack(zipped(&[("Doc/a.csv", "1")]), &empty).is_err());
        assert!(unpack(Cursor::new(b"PK not a zip".to_vec()), &empty).is_err());
        assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
        // Zipped again by hand, without the folder.
        assert!(unpack(zipped(&[("main.typ", "Hi."), ("a/b.typ", "")]), &empty).is_ok());
        assert!(empty.join("a/b.typ").is_file());
    }

    #[test]
    fn a_file_that_opens_out_to_more_than_it_says_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let long = "a".repeat(5000);
        let mut bytes = zipped(&[("Doc/main.typ", &long)]).into_inner();
        // The size it says it has, there and in the list at the end.
        let was = 5000_u32.to_le_bytes();
        let mut at = 0;
        while let Some(i) = bytes[at..].windows(4).position(|w| w == was) {
            bytes[at + i..at + i + 4].copy_from_slice(&50_u32.to_le_bytes());
            at += i + 4;
        }
        let folder = tmp.path().join("in");
        assert_eq!(unpack(Cursor::new(bytes), &folder).unwrap_err(), DAMAGED);
        assert!(!folder.exists());

        let mut bytes = zipped(&[("Doc/main.typ", "Hi."), ("Doc/big.csv", &long)]).into_inner();
        let end = bytes.windows(4).rposition(|w| w == was).unwrap();
        bytes[end..end + 4].copy_from_slice(&0xf000_0000_u32.to_le_bytes());
        let why = unpack(Cursor::new(bytes), &folder).unwrap_err();
        assert!(why.contains("more than Quoin will unpack"), "{why}");
    }
}
