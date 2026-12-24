// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citing straight from Zotero. Zotero answers other programs on the same
//! computer over its local API (`localhost:23119`), read only here and
//! only when its owner allows it in Zotero's settings.
//!
//! A cited item is copied into `zotero.bib` in the document's folder, so
//! the document compiles without Zotero, on any computer. A file of that
//! name that Quoin did not write is the person's own and stays as it is:
//! Quoin's is then `zotero-2.bib`. Which item each
//! entry came from is kept in `.quoin/zotero.json`, and entries are read
//! again from there: change an item in Zotero and the page follows. A key
//! never changes once cited, because the text refers to it.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::Duration;

use quoin_compile::bibliography::{WrittenEntry, with_key, written_entries};
use quoin_source::{Config, Document, Listing};
use serde::{Deserialize, Serialize};
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, read_bibliography, write_atomic};

const ZOTERO: &str = "http://127.0.0.1:23119/api";
/// Which Zotero item each entry of it came from.
const LINKS: &str = ".quoin/zotero.json";
const HEADER: &str = "% Written by Quoin from Zotero. Change these in Zotero: anything changed here\n% is replaced the next time the document is open beside it.\n\n";
/// How the first line of a file of Quoin's starts.
const OURS: &str = "% Written by Quoin from Zotero.";
/// Fields that say something about the person's computer, not the source.
const LEFT_OUT: &[&str] = &["file"];
/// How many items one library lists in the picker.
const SHOWN: &str = "30";
/// The most items Zotero takes by key in one question.
const BATCH: usize = 50;

/// Why Zotero did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// Nothing is listening: Zotero is not running.
    Closed,
    /// It is running and its owner has not let other programs in.
    NotAllowed,
    Other(String),
}

/// A library in Zotero, as its address: `users/0` or `groups/123`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Library {
    address: String,
    /// The group's name; empty for the person's own library.
    name: String,
}

/// An item to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub library: String,
    /// The group it is in, or empty for the person's own library.
    pub group: String,
    pub item: String,
    pub title: String,
    pub authors: String,
    pub year: String,
}

/// What the picker shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Answer {
    Ready { items: Vec<Found> },
    Closed,
    NotAllowed,
}

/// A cited item: its key, and the file the document has to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Added {
    pub key: String,
    pub file: String,
    /// Another Typst file in the folder that holds the bibliography, when
    /// the one being written in does not.
    pub elsewhere: Option<Elsewhere>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Elsewhere {
    pub file: String,
    /// It already names the file asked about.
    pub reads: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Links {
    /// Citation key to where its item is.
    entries: BTreeMap<String, Link>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Link {
    library: String,
    item: String,
}

// `ring` has no post-quantum algorithms, which is why its use is deprecated.
// It is the updater's choice too, and nothing here is encrypted.
#[allow(deprecated)]
pub(crate) fn client() -> Result<reqwest::Client, Trouble> {
    // Building a client fails without a TLS provider, though this one only
    // speaks plain HTTP. The updater sets the same one when it runs first.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        // This never leaves the computer, whatever proxy it uses.
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Quoin")
        .connect_timeout(Duration::from_secs(1))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| Trouble::Other(e.to_string()))
}

async fn get(
    client: &reqwest::Client,
    base: &str,
    path: &str,
    query: &[(&str, &str)],
) -> Result<serde_json::Value, Trouble> {
    let url = reqwest::Url::parse_with_params(&format!("{base}/{path}"), query)
        .map_err(|e| Trouble::Other(e.to_string()))?;
    let answer = client
        .get(url)
        .header("Zotero-API-Version", "3")
        .send()
        .await
        .map_err(|e| {
            if e.is_connect() {
                Trouble::Closed
            } else {
                Trouble::Other("Zotero did not answer.".into())
            }
        })?;
    match answer.status().as_u16() {
        200 => answer.json().await.map_err(|_| {
            Trouble::Other("Zotero answered with something Quoin cannot read.".into())
        }),
        403 => Err(Trouble::NotAllowed),
        code => Err(Trouble::Other(format!(
            "Zotero answered with error {code}."
        ))),
    }
}

/// `users/0`, or `groups/` and a number. Nothing else goes in an address.
fn is_library(address: &str) -> bool {
    match address.split_once('/') {
        Some(("users", id)) => id == "0",
        Some(("groups", id)) => !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
        _ => false,
    }
}

fn is_item(key: &str) -> bool {
    !key.is_empty() && key.len() <= 16 && key.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn text<'a>(value: &'a serde_json::Value, path: &str) -> &'a str {
    value.pointer(path).and_then(|v| v.as_str()).unwrap_or("")
}

/// The person's own library and the groups they are in.
async fn libraries(client: &reqwest::Client, base: &str) -> Result<Vec<Library>, Trouble> {
    let groups = get(client, base, "users/0/groups", &[]).await?;
    let mut out = vec![Library {
        address: "users/0".into(),
        name: String::new(),
    }];
    for group in groups.as_array().into_iter().flatten() {
        if let Some(id) = group.get("id").and_then(|i| i.as_u64()) {
            out.push(Library {
                address: format!("groups/{id}"),
                name: text(group, "/data/name").to_string(),
            });
        }
    }
    Ok(out)
}

async fn search(base: &str, words: &str) -> Result<Vec<Found>, Trouble> {
    let client = client()?;
    let mut out = Vec::new();
    for library in libraries(&client, base).await? {
        let path = format!("{}/items/top", library.address);
        let mut query = vec![("itemType", "-attachment || note"), ("limit", SHOWN)];
        if words.trim().is_empty() {
            query.extend([("sort", "dateModified"), ("direction", "desc")]);
        } else {
            query.push(("q", words.trim()));
        }
        let items = match get(&client, base, &path, &query).await {
            Ok(items) => items,
            // One group that cannot be read does not hide the rest.
            Err(Trouble::Other(_)) if library.address != "users/0" => continue,
            Err(e) => return Err(e),
        };
        for item in items.as_array().into_iter().flatten() {
            let kind = text(item, "/data/itemType");
            let key = text(item, "/key");
            if !is_item(key) || matches!(kind, "attachment" | "note" | "annotation") {
                continue;
            }
            let date = text(item, "/meta/parsedDate");
            out.push(Found {
                library: library.address.clone(),
                group: library.name.clone(),
                item: key.to_string(),
                title: text(item, "/data/title").to_string(),
                authors: text(item, "/meta/creatorSummary").to_string(),
                year: date.split('-').next().unwrap_or("").to_string(),
            });
        }
    }
    Ok(out)
}

/// The BibLaTeX of each of `items` in one library. An item that is gone is
/// left out.
async fn entries(
    base: &str,
    library: &str,
    items: &[String],
) -> Result<BTreeMap<String, WrittenEntry>, Trouble> {
    if !is_library(library) || !items.iter().all(|i| is_item(i)) {
        return Err(Trouble::Other("That is not an item in Zotero.".into()));
    }
    let client = client()?;
    let mut out = BTreeMap::new();
    for some in items.chunks(BATCH) {
        let keys = some.join(",");
        let answer = get(
            &client,
            base,
            &format!("{library}/items"),
            &[
                ("itemKey", keys.as_str()),
                ("include", "biblatex"),
                ("limit", "100"),
            ],
        )
        .await?;
        for item in answer.as_array().into_iter().flatten() {
            let Ok(mut written) = written_entries(text(item, "/biblatex"), LEFT_OUT) else {
                continue;
            };
            if !written.is_empty() {
                out.insert(text(item, "/key").to_string(), written.remove(0));
            }
        }
    }
    Ok(out)
}

/// `wanted` as a key Typst can cite and nothing else has.
pub(crate) fn free_key(wanted: &str, taken: &HashSet<String>) -> String {
    let clean: String = wanted
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
        .collect();
    let clean = clean.trim_matches([':', '.', '-']);
    let base = if clean.is_empty() { "zotero" } else { clean };
    if !taken.contains(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|k| !taken.contains(k))
        .unwrap_or_default()
}

fn read_links(root: &Path) -> Result<Links, String> {
    match std::fs::read_to_string(root.join(LINKS)) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|_| format!("{LINKS} in the document’s folder is damaged.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Links::default()),
        Err(e) => Err(crate::words::words(e)),
    }
}

fn own_file(root: &Path) -> Result<String, String> {
    file_of(root, "zotero", OURS)
}

/// The bibliography file Quoin writes, in the document's folder: `name.bib`,
/// or the first after it with a number that is free or has a file of Quoin's,
/// which starts with `ours`.
pub(crate) fn file_of(root: &Path, name: &str, ours: &str) -> Result<String, String> {
    let names = (1..).map(|n| match n {
        1 => format!("{name}.bib"),
        n => format!("{name}-{n}.bib"),
    });
    for name in names {
        match std::fs::read(root.join(&name)) {
            Ok(bytes) if !bytes.starts_with(ours.as_bytes()) => {}
            Ok(_) => return Ok(name),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(name),
            Err(e) => return Err(format!("{name} cannot be read: {}", crate::words::words(e))),
        }
    }
    unreachable!("the names do not end")
}

fn read_entries(root: &Path, file: &str) -> Result<Vec<WrittenEntry>, String> {
    match std::fs::read_to_string(root.join(file)) {
        Ok(text) => written_entries(&text, &[]).map_err(|e| format!("{file} cannot be read: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(crate::words::words(e)),
    }
}

fn write_entries(root: &Path, file: &str, entries: &[WrittenEntry]) -> Result<(), String> {
    let mut text = HEADER.to_string();
    for entry in entries {
        text.push_str(entry.text.trim_end());
        text.push_str("\n\n");
    }
    text.truncate(text.trim_end().len());
    text.push('\n');
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&root.join(file), text.as_bytes())
        .map_err(|e| format!("{file} could not be written: {}", crate::words::words(e)))
}

/// Puts `entry`, the item `link`, in the document's folder and answers its
/// key and the file that has it: the ones it had before if it is there
/// already.
fn keep(root: &Path, link: &Link, entry: &WrittenEntry) -> Result<(String, String), String> {
    let mut links = read_links(root)?;
    let file = own_file(root)?;
    let mut entries = read_entries(root, &file)?;
    let taken = keys_elsewhere(root, &file);
    let known = links
        .entries
        .iter()
        .find(|(_, l)| *l == link)
        .map(|(k, _)| k.clone());
    // The person has taken this entry over, in a file of their own. While
    // Quoin's file has it too, theirs is a copy, and Typst refuses a key
    // that is in two bibliography files.
    if let Some((key, theirs)) = known
        .as_ref()
        .filter(|k| !entries.iter().any(|e| e.key == **k))
        .and_then(|k| taken.get_key_value(k))
    {
        return Ok((key.clone(), theirs.clone()));
    }
    let key = known.unwrap_or_else(|| {
        let ours = entries.iter().map(|e| e.key.clone());
        free_key(&entry.key, &taken.keys().cloned().chain(ours).collect())
    });
    let entry = with_key(entry, &key)?;
    match entries.iter_mut().find(|e| e.key == key) {
        Some(old) => *old = entry,
        None => entries.push(entry),
    }
    write_entries(root, &file, &entries)?;
    links.entries.insert(key.clone(), link.clone());
    let json = serde_json::to_string_pretty(&links).map_err(|e| e.to_string())? + "\n";
    write_atomic(&root.join(LINKS), json.as_bytes())
        .map_err(|e| format!("{LINKS} could not be written: {}", crate::words::words(e)))?;
    Ok((key, file))
}

/// Keys in the bibliography files that are not Quoin's `file`, each with
/// the file it is in.
pub(crate) fn keys_elsewhere(root: &Path, file: &str) -> BTreeMap<String, String> {
    let all = read_bibliography(root).entries.into_iter();
    all.filter(|e| e.file != file)
        .map(|e| (e.key, e.file))
        .collect()
}

/// `written` in the file `from`, as a path from the document's folder.
/// Nothing for a package or a way out of the folder.
pub(crate) fn from_root(from: &str, written: &str) -> Option<String> {
    if written.starts_with('@') {
        return None;
    }
    let mut parts: Vec<&str> = match written.starts_with('/') {
        true => Vec::new(),
        false => from.split('/').rev().skip(1).collect(),
    };
    if !written.starts_with('/') {
        parts.reverse();
    }
    for part in written.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The Typst files that `first` is made of, itself included, each with its
/// text, in the order they are read.
pub(crate) fn made_of(
    first: &str,
    text: &impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut next = vec![first.to_string()];
    while let Some(file) = next.pop() {
        if out.iter().any(|(f, _)| *f == file) {
            continue;
        }
        let Some(source) = text(&file) else { continue };
        let modules = quoin_source::reads(&source).modules;
        // The first of them is the next to come off the end.
        next.extend(modules.iter().rev().filter_map(|m| from_root(&file, m)));
        out.push((file, source));
    }
    out
}

/// Another file of the same document that holds its bibliography, when the
/// file being written in does not. With none anywhere, a chapter's goes in
/// the main file, or it would print in the middle of the document (#212).
/// Files in the folder that the document does not use say nothing about it.
pub(crate) fn elsewhere(
    main: &str,
    writing: &str,
    file: &str,
    text: impl Fn(&str) -> Option<String>,
) -> Option<Elsewhere> {
    let mut parts = made_of(main, &text);
    if !parts.iter().any(|(f, _)| f == writing) {
        // A document of its own beside the open one.
        parts = made_of(writing, &text);
    }
    let holds = |source: &str| quoin_source::reads(source).bibliography;
    if parts.iter().any(|(f, s)| f == writing && holds(s)) {
        return None;
    }
    // The first of the parts is the file they are all in.
    let (found, _) = parts
        .iter()
        .find(|(_, s)| holds(s))
        .or_else(|| parts.first().filter(|(f, _)| f != writing))?;
    Some(Elsewhere {
        // The list of files may be in another part again.
        reads: parts.iter().any(|(_, s)| quoin_source::names_file(s, file)),
        file: found.clone(),
    })
}

/// What a citation needs besides itself (#187).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Needs {
    /// A file with the entry, for the bibliography to read. Nothing when it
    /// reads one already, or when Quoin cannot tell what it reads.
    pub add: Option<String>,
    /// The part of the document that holds the bibliography, or is to, when
    /// that is not the one being written in.
    pub holder: Option<String>,
}

/// What it takes for a citation of an entry that is in each of `files` to
/// find it. Typst refuses an entry it reads twice, so one is added only
/// when the document surely reads none of them.
pub(crate) fn needs(
    main: &str,
    writing: &str,
    files: &[String],
    text: impl Fn(&str) -> Option<String>,
) -> Needs {
    let computed =
        |parts: &[(String, String)]| parts.iter().any(|(_, s)| quoin_source::reads(s).computed);
    let mut parts = made_of(main, &text);
    if !parts.iter().any(|(f, _)| f == writing) {
        if computed(&parts) {
            return Needs::default();
        }
        // A document of its own beside the open one.
        parts = made_of(writing, &text);
    }
    let listed = parts.iter().any(|(part, source)| {
        let words = quoin_source::reads(source).words;
        files.iter().any(|file| {
            quoin_source::names_file(source, file)
                || words
                    .iter()
                    .any(|w| from_root(part, w).as_ref() == Some(file))
        })
    });
    let Some(file) = files.first().filter(|_| !listed) else {
        return Needs::default();
    };
    let holder = parts
        .iter()
        .filter(|(_, source)| quoin_source::reads(source).bibliography)
        .min_by_key(|(part, _)| part != writing);
    let clear = match holder {
        Some((_, source)) => matches!(
            Document::open(source, Config::default()).list_bibliography(file),
            Listing::Add(_)
        ),
        // One may be in a part that code chooses.
        None => !computed(&parts),
    };
    if !clear {
        return Needs::default();
    }
    Needs {
        add: Some(file.clone()),
        holder: holder
            .or(parts.first())
            .map(|(part, _)| part.clone())
            .filter(|part| part != writing),
    }
}

/// Reads every linked entry again and answers whether any changed. With no
/// links it asks Zotero nothing.
async fn refresh(base: &str, root: &Path) -> Result<bool, String> {
    let links = read_links(root)?;
    let mut by_library: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for link in links.entries.values() {
        by_library
            .entry(&link.library)
            .or_default()
            .push(link.item.clone());
    }
    let mut fresh: BTreeMap<(String, String), WrittenEntry> = BTreeMap::new();
    for (library, items) in by_library {
        match entries(base, library, &items).await {
            Ok(found) => {
                fresh.extend(
                    found
                        .into_iter()
                        .map(|(item, e)| ((library.to_string(), item), e)),
                );
            }
            // Zotero closed, or a group this person is not in: what the
            // document has stays.
            Err(Trouble::Closed | Trouble::NotAllowed) => return Ok(false),
            Err(Trouble::Other(_)) => {}
        }
    }
    let file = own_file(root)?;
    let taken = keys_elsewhere(root, &file);
    let mut entries = read_entries(root, &file)?;
    let mut changed = false;
    for (key, link) in &links.entries {
        let Some(new) = fresh.get(&(link.library.clone(), link.item.clone())) else {
            continue;
        };
        let new = with_key(new, key)?;
        match entries.iter_mut().find(|e| e.key == *key) {
            Some(old) if *old == new => continue,
            Some(old) => *old = new,
            // The person has taken this entry over, in a file of their own.
            None if taken.contains_key(key) => continue,
            None => entries.push(new),
        }
        changed = true;
    }
    if changed {
        write_entries(root, &file, &entries)?;
    }
    Ok(changed)
}

/// Items in Zotero matching `words`, or the newest when there are none.
#[tauri::command]
pub async fn zotero_search(words: String) -> Result<Answer, String> {
    match search(ZOTERO, &words).await {
        Ok(items) => Ok(Answer::Ready { items }),
        Err(Trouble::Closed) => Ok(Answer::Closed),
        Err(Trouble::NotAllowed) => Ok(Answer::NotAllowed),
        Err(Trouble::Other(why)) => Err(why),
    }
}

/// Copies an item into the document's bibliography, for citing in `writing`.
#[tauri::command]
pub async fn zotero_add<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    library: String,
    item: String,
    writing: String,
) -> Result<Added, String> {
    let root = documents.root(window.label())?;
    let mut found = entries(ZOTERO, &library, std::slice::from_ref(&item))
        .await
        .map_err(|e| match e {
            Trouble::Closed => "Zotero is not running any more.".into(),
            Trouble::NotAllowed => "Zotero does not let other programs read it.".into(),
            Trouble::Other(why) => why,
        })?;
    let entry = found
        .remove(&item)
        .ok_or("Zotero has no reference to give for that item.")?;
    let (key, file) = keep(&root, &Link { library, item }, &entry)?;
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    open.compiler.refresh();
    let main = open.location.main.clone();
    let elsewhere = elsewhere(&main, &writing, &file, |f| open.compiler.source(f));
    Ok(Added {
        key,
        file,
        elsewhere,
    })
}

/// Reads the document's Zotero entries again. The folder watcher sees the
/// file change and redraws the page.
#[tauri::command]
pub async fn zotero_refresh<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<bool, String> {
    let root = documents.root(window.label())?;
    refresh(ZOTERO, &root).await
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("quoin-zotero-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Answers as the local API is documented to: `answer` gets the path
    /// and query and gives a status and a body.
    fn stand_in(
        answer: impl Fn(&str) -> (u16, String) + Send + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let path = first.split(' ').nth(1).unwrap().to_string();
                let (code, body) = answer(&path);
                log.lock().unwrap().push(path);
                let _ = write!(
                    stream,
                    "HTTP/1.0 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (base, asked)
    }

    /// The name Quoin's file has where nothing else took it.
    const FILE: &str = "zotero.bib";
    const ENGINE: &str = "@article{lovelace_sketch_1843,\n\ttitle = {Sketch of the {Analytical} {Engine}},\n\tauthor = {Lovelace, Ada},\n\tdate = {1843},\n\tfile = {PDF:/home/ada/Zotero/storage/AB/x.pdf:application/pdf},\n}\n";

    fn item(key: &str, biblatex: &str) -> String {
        serde_json::json!([{ "key": key, "biblatex": biblatex }]).to_string()
    }

    fn run<T>(f: impl Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn it_searches_every_library_and_leaves_notes_out() {
        let (base, asked) = stand_in(|path| {
            let body = if path.starts_with("/api/users/0/groups") {
                r#"[{"id":77,"data":{"id":77,"name":"Reading group"}}]"#
            } else if path.starts_with("/api/users/0/") {
                r#"[{"key":"ABCD2345","meta":{"creatorSummary":"Lovelace","parsedDate":"1843-09-01"},"data":{"itemType":"journalArticle","title":"Sketch"}},{"key":"NOTE2345","meta":{},"data":{"itemType":"note"}}]"#
            } else {
                r#"[{"key":"WXYZ2345","meta":{},"data":{"itemType":"book","title":"No author"}}]"#
            };
            (200, body.to_string())
        });
        let found = run(search(&base, "analytical & co")).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            (&*found[0].authors, &*found[0].year, &*found[0].group),
            ("Lovelace", "1843", "")
        );
        assert_eq!(
            (&*found[1].library, &*found[1].group, &*found[1].year),
            ("groups/77", "Reading group", "")
        );
        let asked = asked.lock().unwrap();
        assert!(asked[1].contains("q=analytical+%26+co"), "{asked:?}");
    }

    #[test]
    fn it_says_whether_zotero_is_closed_or_shut() {
        // A port nothing listens on.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert_eq!(
            run(search(&format!("http://{port}/api"), "")),
            Err(Trouble::Closed)
        );
        let (base, _) = stand_in(|_| (403, "Local API is not enabled".into()));
        assert_eq!(run(search(&base, "")), Err(Trouble::NotAllowed));
    }

    #[test]
    fn a_cited_item_is_kept_in_the_folder_and_follows_zotero() {
        let now = Arc::new(Mutex::new(item("ABCD2345", ENGINE)));
        let served = now.clone();
        let (base, asked) = stand_in(move |_| (200, served.lock().unwrap().clone()));
        let folder = Folder::new("follow");
        // The key is taken by another file.
        fs::write(
            folder.0.join("refs.bib"),
            "@book{lovelace_sketch_1843, title = {Other}}\n",
        )
        .unwrap();

        // Nothing linked: Zotero is not asked.
        assert_eq!(run(refresh(&base, &folder.0)), Ok(false));
        assert!(asked.lock().unwrap().is_empty());

        let link = Link {
            library: "users/0".into(),
            item: "ABCD2345".into(),
        };
        let found = run(entries(&base, "users/0", &["ABCD2345".into()])).unwrap();
        let (key, file) = keep(&folder.0, &link, &found["ABCD2345"]).unwrap();
        assert_eq!((&*key, &*file), ("lovelace_sketch_1843-2", FILE));
        assert_eq!(keep(&folder.0, &link, &found["ABCD2345"]).unwrap().0, key);
        let bib = folder.read(FILE);
        assert!(bib.starts_with("% Written by Quoin from Zotero."), "{bib}");
        assert!(!bib.contains("/home/ada"), "{bib}");
        let listed = read_bibliography(&folder.0);
        assert_eq!(listed.problems, Vec::<String>::new());
        let ours = listed.entries.iter().find(|e| e.key == key).unwrap();
        assert_eq!(ours.title, "Sketch of the Analytical Engine");

        // The same answer writes nothing.
        assert_eq!(run(refresh(&base, &folder.0)), Ok(false));
        assert_eq!(folder.read(FILE), bib);

        // A new date and a new key in Zotero: the date follows, the key stays.
        *now.lock().unwrap() = item(
            "ABCD2345",
            &ENGINE
                .replace("{1843}", "{1842}")
                .replace("lovelace_", "ada_"),
        );
        assert_eq!(run(refresh(&base, &folder.0)), Ok(true));
        let ours = read_bibliography(&folder.0);
        let ours = ours.entries.iter().find(|e| e.key == key).unwrap();
        assert_eq!(ours.year, Some(1842));

        // Deleted in Zotero, or Zotero shut: the document keeps its entry.
        *now.lock().unwrap() = "[]".into();
        assert_eq!(run(refresh(&base, &folder.0)), Ok(false));
        assert!(folder.read(FILE).contains(&key));
    }

    #[test]
    fn a_damaged_file_is_not_written_over() {
        let folder = Folder::new("damaged");
        let half = format!("{HEADER}@article{{half, title = {{");
        fs::write(folder.0.join(FILE), &half).unwrap();
        let link = Link {
            library: "users/0".into(),
            item: "ABCD2345".into(),
        };
        let entry = written_entries(ENGINE, LEFT_OUT).unwrap().remove(0);
        assert!(keep(&folder.0, &link, &entry).is_err());
        assert_eq!(folder.read(FILE), half);
    }

    #[test]
    fn a_file_of_that_name_that_quoin_did_not_write_stays_as_it_is() {
        let (base, _) = stand_in(|_| (200, item("ABCD2345", ENGINE)));
        let folder = Folder::new("theirs");
        let theirs = "% My list.\r\n@string{cup = \"CUP\"}\r\n@book{own,\r\n  title = {Mine},\r\n  publisher = cup\r\n}\r\n@comment{later}\r\n";
        fs::write(folder.0.join(FILE), theirs).unwrap();
        let link = Link {
            library: "users/0".into(),
            item: "ABCD2345".into(),
        };
        let entry = written_entries(ENGINE, LEFT_OUT).unwrap().remove(0);
        let (key, file) = keep(&folder.0, &link, &entry).unwrap();
        assert_eq!((&*key, &*file), ("lovelace_sketch_1843", "zotero-2.bib"));
        assert_eq!(folder.read(FILE), theirs);
        // It goes on using the same one.
        assert_eq!(keep(&folder.0, &link, &entry).unwrap().1, file);
        assert_eq!(run(refresh(&base, &folder.0)), Ok(false));
        assert!(!folder.0.join("zotero-3.bib").exists());
        // Nor does a copy of it draw the citation away.
        fs::write(folder.0.join("backup.bib"), folder.read(&file)).unwrap();
        assert_eq!(keep(&folder.0, &link, &entry).unwrap().1, file);
        fs::remove_file(folder.0.join("backup.bib")).unwrap();

        // Taken over: the note at the top is gone, and so is Quoin.
        let own = folder.read(&file).replace(HEADER, "");
        fs::write(folder.0.join(&file), &own).unwrap();
        assert_eq!(run(refresh(&base, &folder.0)), Ok(false));
        assert_eq!(keep(&folder.0, &link, &entry).unwrap(), (key, file.clone()));
        assert_eq!(folder.read(&file), own);
        assert!(!folder.0.join("zotero-3.bib").exists());
    }

    #[test]
    fn addresses_from_a_document_cannot_reach_anything_else() {
        for library in [
            "users/1",
            "groups/",
            "groups/../x",
            "../connector",
            "groups/7?x",
        ] {
            assert!(!is_library(library), "{library}");
        }
        assert!(is_library("users/0") && is_library("groups/77"));
        assert!(!is_item("A/../B") && !is_item("") && is_item("ABCD2345"));
    }

    #[test]
    fn keys_are_ones_typst_can_cite() {
        let taken = HashSet::from(["a".to_string(), "a-2".to_string()]);
        assert_eq!(free_key("a", &taken), "a-3");
        assert_eq!(free_key("müller+2020/x.", &taken), "müller2020x");
        assert_eq!(free_key("{}", &taken), "zotero");
    }

    #[test]
    fn it_finds_the_part_that_holds_the_bibliography() {
        let look = |files: &[(&str, &str)], writing: &str| {
            let files: BTreeMap<String, String> = files
                .iter()
                .map(|(f, s)| (f.to_string(), s.to_string()))
                .collect();
            elsewhere("main.typ", writing, FILE, |f| files.get(f).cloned())
        };
        let end = |reads| {
            Some(Elsewhere {
                file: "parts/end.typ".into(),
                reads,
            })
        };
        let main = "// bibliography(\n#include \"parts/one.typ\"\n#include \"/parts/end.typ\"\n";
        let files = [
            ("main.typ", main),
            ("parts/one.typ", "#import \"../look.typ\": *\nWords.\n"),
            ("parts/end.typ", "#bibliography(\"a.bib\")\n"),
            ("look.typ", "#let x = 1\n"),
        ];
        assert_eq!(look(&files, "main.typ"), end(false));
        assert_eq!(look(&files, "parts/one.typ"), end(false));
        assert_eq!(look(&files, "parts/end.typ"), None);

        // Its list of files is in a part of its own.
        let mut listed = files;
        listed[2].1 = "#import \"/look.typ\": *\n#bibliography(refs)\n";
        listed[3].1 = "#let refs = (\"/zotero.bib\",)\n";
        assert_eq!(look(&listed, "main.typ"), end(true));

        // A file that the document does not use is not part of it.
        let old = [
            ("main.typ", "Words.\n"),
            ("old.typ", "#bibliography(\"a.bib\")\n"),
        ];
        assert_eq!(look(&old, "main.typ"), None);
        assert_eq!(look(&old, "old.typ"), None);

        // With none yet, a chapter's goes at the end of the document.
        let mut none = files;
        none[2].1 = "The end.\n";
        let main = Elsewhere {
            file: "main.typ".into(),
            reads: false,
        };
        assert_eq!(look(&none, "parts/one.typ"), Some(main));
        assert_eq!(look(&none, "main.typ"), None);

        // This file has one, deep in its code.
        let deep = [
            (
                "main.typ",
                "#import \"look.typ\": *\n#show: d => {\n  d\n  bibliography(\"a.bib\")\n}\n",
            ),
            ("look.typ", "#let ends() = bibliography(\"b.bib\")\n"),
        ];
        assert_eq!(look(&deep, "main.typ"), None);
    }

    #[test]
    fn a_citation_adds_a_file_only_when_nothing_reads_its_entry() {
        let look = |files: &[(&str, &str)], writing: &str, having: &[&str]| {
            let files: BTreeMap<String, String> = files
                .iter()
                .map(|(f, s)| (f.to_string(), s.to_string()))
                .collect();
            let having: Vec<String> = having.iter().map(|f| f.to_string()).collect();
            let found = needs("main.typ", writing, &having, |f| files.get(f).cloned());
            (found.add, found.holder)
        };
        let add = |file: &str| (Some(file.to_string()), None);
        let nothing = (None, None);
        let refs = [("main.typ", "@a\n#bibliography(\"refs.bib\")\n")];
        assert_eq!(look(&refs, "main.typ", &["new.bib"]), add("new.bib"));
        // A newer copy of the file holds the entry too.
        let both = ["refs-2.bib", "refs.bib"];
        assert_eq!(look(&refs, "main.typ", &both), nothing);
        let bare = [("main.typ", "Words.\n")];
        assert_eq!(look(&bare, "main.typ", &["a.bib"]), add("a.bib"));

        // A path is read from the folder of the file it is in.
        let chapters = [
            ("main.typ", "#include \"chapters/one.typ\"\n"),
            ("chapters/one.typ", "@a\n#bibliography(\"refs.bib\")\n"),
        ];
        for writing in ["main.typ", "chapters/one.typ"] {
            assert_eq!(look(&chapters, writing, &["chapters/refs.bib"]), nothing);
        }
        assert_eq!(
            look(&chapters, "main.typ", &["new.bib"]),
            (Some("new.bib".into()), Some("chapters/one.typ".into()))
        );
        let own = look(&chapters, "chapters/one.typ", &["new.bib"]);
        assert_eq!(own, add("new.bib"));

        // The first citation in a chapter puts the list in the main file.
        let mut unread = chapters;
        unread[1].1 = "Words.\n";
        assert_eq!(
            look(&unread, "chapters/one.typ", &["new.bib"]),
            (Some("new.bib".into()), Some("main.typ".into()))
        );
        assert_eq!(look(&unread, "main.typ", &["new.bib"]), add("new.bib"));

        // What code reads or includes, Quoin cannot tell.
        for source in [
            "#bibliography(read(\"a.bib\", encoding: none))\n",
            "#for n in (1, 2) { include \"parts/\" + str(n) + \".typ\" }\n",
        ] {
            let main = [("main.typ", source)];
            assert_eq!(look(&main, "main.typ", &["new.bib"]), nothing, "{source}");
        }
        let hidden = [
            ("main.typ", "#include \"parts/\" + \"one\" + \".typ\"\n"),
            ("parts/one.typ", "Words.\n"),
        ];
        assert_eq!(look(&hidden, "parts/one.typ", &["new.bib"]), nothing);
    }

    #[test]
    fn paths_are_followed_from_the_file_they_are_in() {
        for (from, written, path) in [
            ("main.typ", "a.typ", Some("a.typ")),
            ("x/y/main.typ", "../a.typ", Some("x/a.typ")),
            ("x/main.typ", "/a/./b.typ", Some("a/b.typ")),
            ("main.typ", "../a.typ", None),
            ("main.typ", "@preview/x:1.0.0", None),
        ] {
            assert_eq!(from_root(from, written).as_deref(), path, "{written}");
        }
    }
}
