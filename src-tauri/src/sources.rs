// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sources the person writes in Quoin (issue #280). They are kept in
//! `sources.bib` in the document's folder, or under the next name when
//! somebody else's file has that one. Quoin changes no other bibliography:
//! those belong to whoever made them, or to Zotero.
//!
//! A DOI is looked up only when the person asks, at doi.org, which hands the
//! question on to whoever registered it. Nothing but the DOI is sent.

use std::path::Path;
use std::time::Duration;

use quoin_compile::sources::{self as written, Source};
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, write_atomic};
use crate::zotero::{Added, elsewhere, file_of, free_key, keys_elsewhere};

const DOI: &str = "https://doi.org";
/// How the first line of the file starts, by which Quoin knows it.
const OURS: &str = "% Sources written in Quoin.";
const HEADER: &str = "% Sources written in Quoin. Change them there, with Citation, or here.\n\n";
/// Far more than anybody says of one work.
const MOST: usize = 1 << 20;

pub(crate) fn own_file(root: &Path) -> Result<String, String> {
    file_of(root, "sources", OURS)
}

fn read(root: &Path, file: &str) -> Result<String, String> {
    match quoin_compile::read_text(root, file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HEADER.into()),
        Err(e) => Err(format!("{file} cannot be read: {}", crate::words::words(e))),
    }
}

/// Writes `source` as `key`, or under a key of its own, and answers the key
/// and the file.
fn keep(root: &Path, key: Option<&str>, source: &Source) -> Result<(String, String), String> {
    let file = own_file(root)?;
    let text = read(root, &file)?;
    let key = match key {
        Some(key) => {
            // It may have been taken out since the form opened.
            written::read_source(&text, key)?;
            key.to_owned()
        }
        None => {
            let own = quoin_compile::bibliography::read_entries(&file, &text)?;
            let taken = keys_elsewhere(root, &file).into_keys();
            let taken = taken.chain(own.into_iter().map(|e| e.key)).collect();
            free_key(&written::key(source), &taken)
        }
    };
    let text = written::write_source(&text, &key, source)?;
    // Never write what Typst could not read.
    quoin_compile::bibliography::read_entries(&file, &text)?;
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&root.join(&file), text.as_bytes())
        .map_err(|e| format!("{file} could not be written: {}", crate::words::words(e)))?;
    Ok((key, file))
}

const UNSAID: &str =
    "Its publisher gives no details Quoin can read. You can fill in the form yourself.";

#[allow(deprecated)] // The updater's choice; a second one would double the crypto code.
async fn look_up(from: &str, doi: &str) -> Result<Source, String> {
    let doi = written::doi(doi).ok_or(written::NOT_A_DOI)?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .https_only(from.starts_with("https://"))
        .user_agent("Quoin")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let mut url = reqwest::Url::parse(from).map_err(|e| e.to_string())?;
    // Each part is written as an address needs it, so that nothing in a DOI
    // can be anything else.
    url.path_segments_mut()
        .map_err(|()| "That is not an address.")?
        .clear()
        .extend(doi.split('/'));
    let failed = |e: reqwest::Error| {
        if e.is_connect() {
            "It could not be looked up: this computer cannot reach doi.org. You can fill in the form yourself."
        } else if e.is_redirect() {
            // Sent on to a plain page, or round in circles: doi.org knows it,
            // and its publisher keeps no details to be read.
            UNSAID
        } else {
            "It could not be looked up: no answer came. Try again, or fill in the form yourself."
        }
    };
    let mut answer = client
        .get(url)
        .header("Accept", "application/vnd.citationstyles.csl+json")
        .send()
        .await
        .map_err(failed)?;
    match answer.status().as_u16() {
        200 => {}
        404 => return Err("Nothing has that DOI. Check it against the source.".into()),
        code => {
            return Err(format!(
                "It could not be looked up: the answer was error {code}. You can fill in the form yourself."
            ));
        }
    }
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(failed)? {
        if body.len() + part.len() > MOST {
            return Err(UNSAID.into());
        }
        body.extend_from_slice(&part);
    }
    let said = serde_json::from_slice(&body).map_err(|_| UNSAID)?;
    let source = written::from_csl(&said).ok_or(UNSAID)?;
    // The one that was asked about, whatever the answer calls it.
    Ok(Source { doi, ..source })
}

/// What a publisher says of the work with this DOI.
#[tauri::command]
pub async fn look_up_doi(doi: String) -> Result<Source, String> {
    look_up(DOI, &doi).await
}

/// Keeps a new source in the document, for citing in `writing`.
#[tauri::command]
pub fn add_source<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    source: Source,
    writing: String,
) -> Result<Added, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    let (key, file) = keep(&open.location.root, None, &source)?;
    open.compiler.refresh();
    let main = open.location.main.clone();
    let elsewhere = elsewhere(&main, &writing, &file, |f| open.compiler.source(f));
    Ok(Added {
        key,
        file,
        elsewhere,
    })
}

/// A source written in Quoin, for the form.
#[tauri::command]
pub fn read_source<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    key: String,
) -> Result<Source, String> {
    let root = documents.root(window.label())?;
    written::read_source(&read(&root, &own_file(&root)?)?, &key)
}

/// Changes one. The folder watcher sees the file change and redraws the page.
#[tauri::command]
pub fn change_source<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    key: String,
    source: Source,
) -> Result<(), String> {
    let root = documents.root(window.label())?;
    keep(&root, Some(&key), &source).map(drop)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use quoin_compile::sources::{Kind, Name};

    use std::fs;

    use super::*;

    fn source(title: &str, family: &str) -> Source {
        Source {
            title: title.into(),
            date: "2021".into(),
            authors: vec![Name {
                family: family.into(),
                given: "Ada".into(),
            }],
            ..Source::default()
        }
    }

    #[test]
    fn sources_go_in_a_file_of_their_own() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let theirs = "@book{lovelace2021, title = {Theirs}}\n";
        fs::write(root.join("sources.bib"), theirs).unwrap();
        let first = keep(root, None, &source("One", "Lovelace")).unwrap();
        assert_eq!(first, ("lovelace2021-2".into(), "sources-2.bib".into()));
        let second = keep(root, None, &source("Two", "Lovelace")).unwrap();
        assert_eq!(second.0, "lovelace2021-3");
        assert_eq!(
            fs::read_to_string(root.join("sources.bib")).unwrap(),
            theirs
        );

        // The key stays, for the writing has it.
        let changed = source("Another", "Byron");
        keep(root, Some(&first.0), &changed).unwrap();
        let text = read(root, "sources-2.bib").unwrap();
        assert_eq!(written::read_source(&text, &first.0).unwrap(), changed);
        assert!(text.starts_with(OURS) && text.contains("{Two}"), "{text}");
        assert!(keep(root, Some("gone"), &changed).is_err());
        let own = crate::document::read_bibliography(root).own;
        assert_eq!(own.as_deref(), Some("sources-2.bib"));
    }

    /// Answers one question with `code` and `body`, and gives what was asked.
    fn ask(doi: &str, code: u16, body: &'static str) -> (Result<Source, String>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let from = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let asked: Vec<String> = lines
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .collect();
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.0 {code} X\r\nContent-Length: {length}\r\n\r\n{body}"
            );
            asked.join("\n")
        });
        let answer = tauri::async_runtime::block_on(look_up(&from, doi));
        (answer, asked.join().unwrap())
    }

    #[test]
    fn a_doi_is_looked_up_and_nothing_else_is_said() {
        let body = r#"{"type":"book","title":"Tides","author":[{"family":"Lovelace","given":"Ada"}],"issued":{"date-parts":[[2021]]},"DOI":"10.1000/OTHER"}"#;
        let (found, asked) = ask("https://doi.org/10.1000/a#b?c", 200, body);
        let found = found.unwrap();
        assert_eq!((found.kind, found.title.as_str()), (Kind::Book, "Tides"));
        assert_eq!(found.doi, "10.1000/a#b?c");
        assert!(
            asked.starts_with("GET /10.1000/a%23b%3Fc HTTP/1.1\n"),
            "{asked}"
        );
        let asked = asked.to_lowercase();
        assert!(asked.contains("accept: application/vnd.citationstyles.csl+json"));
        let said: Vec<&str> = asked
            .lines()
            .skip(1)
            .filter_map(|l| l.split(':').next())
            .collect();
        for name in &said {
            assert!(["accept", "user-agent", "host"].contains(name), "{asked}");
        }

        let why = |doi, code, body| ask(doi, code, body).0.unwrap_err();
        assert!(why("10.1000/1", 404, "").starts_with("Nothing has that DOI"));
        assert!(why("10.1000/1", 503, "").contains("error 503"));
        assert!(why("10.1000/1", 200, "<html>").starts_with("Its publisher gives no details"));
        // One that is only ever sent on to somewhere else.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let from = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let _ = lines
                    .map_while(Result::ok)
                    .take_while(|l| !l.is_empty())
                    .count();
                let _ = write!(
                    stream,
                    "HTTP/1.0 302 X\r\nLocation: /round\r\nContent-Length: 0\r\n\r\n"
                );
            }
        });
        let round = tauri::async_runtime::block_on(look_up(&from, "10.1000/1"));
        assert_eq!(round.unwrap_err(), UNSAID);
        let offline = look_up("http://127.0.0.1:9", "10.1000/1");
        let why = tauri::async_runtime::block_on(offline).unwrap_err();
        assert!(why.contains("cannot reach doi.org"), "{why}");
        let wrong = tauri::async_runtime::block_on(look_up("http://127.0.0.1:9", "182"));
        assert_eq!(wrong.unwrap_err(), written::NOT_A_DOI);
    }
}
