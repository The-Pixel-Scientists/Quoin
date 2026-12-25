// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grammar (#288): Quoin's own rules for common slips, or LanguageTool when
//! the person runs it on this computer. The interface sends the paragraphs
//! it shows and underlines what is answered. Nothing is sent to any other
//! computer: an address that is not this one is refused.
//!
//! What a person ignores belongs to the document, in `.quoin/grammar.txt`,
//! one per line, as the words added to its spelling do.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use quoin_grammar::{English, Finding, THING};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, write_atomic};

/// Where a document keeps what is to be left alone.
const IGNORED: &str = ".quoin/grammar.txt";

/// The most paragraphs looked at in one call.
const MOST: usize = 5_000;

/// About how much LanguageTool is sent at a time, in letters.
const AT_A_TIME: usize = 20_000;

/// One finding as the document keeps it: the rule, and the words it is about
/// with the word on either side, so that the same slip elsewhere still counts.
fn name(paragraph: &str, finding: &Finding) -> String {
    let units: Vec<u16> = paragraph.encode_utf16().collect();
    let part = |from: usize, to: usize| {
        let part = units.get(from.min(units.len())..to.min(units.len()));
        String::from_utf16_lossy(part.unwrap_or_default())
    };
    let before = part(0, finding.from);
    let after = part(finding.to, units.len());
    let words = [
        before.split_whitespace().next_back().unwrap_or_default(),
        &part(finding.from, finding.to),
        after.split_whitespace().next().unwrap_or_default(),
    ]
    .join(" ");
    let words: Vec<&str> = words.split_whitespace().collect();
    format!("{}: {}", finding.rule, words.join(" "))
}

/// What the document leaves alone.
fn read_ignored(root: &Path) -> std::io::Result<HashSet<String>> {
    let text = match quoin_compile::read_text(root, IGNORED) {
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        read => read?,
    };
    let lines = text.lines().map(str::trim);
    let kept = lines.filter(|l| !l.is_empty() && !l.starts_with('#'));
    Ok(kept.map(String::from).collect())
}

fn ignore(root: &Path, name: String) -> Result<(), String> {
    // Written whole, so what is there has to have been read.
    let there = read_ignored(root)
        .map_err(|e| format!("{IGNORED} could not be read: {}", crate::words::words(e)))?;
    let mut all: Vec<String> = there.into_iter().collect();
    if all.contains(&name) {
        return Ok(());
    }
    all.push(name);
    all.sort();
    let text = format!(
        "# What the grammar check leaves alone in this document. One per line.\n{}\n",
        all.join("\n")
    );
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&root.join(IGNORED), text.as_bytes()).map_err(crate::words::words)
}

/// `address` when it is LanguageTool's on this computer, or why it is not.
fn server(address: &str) -> Result<Url, String> {
    let address = address.trim().trim_end_matches('/');
    let whole = match address.contains("://") {
        true => address.to_owned(),
        false => format!("http://{address}"),
    };
    // People copy the address with or without what is after the port.
    let base = whole.trim_end_matches("/v2/check").trim_end_matches("/v2");
    let url = Url::parse(&format!("{base}/v2/check"))
        .map_err(|_| format!("“{address}” is not an address."))?;
    let host = url.host_str().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let here = host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    match here && url.scheme() == "http" {
        true => Ok(url),
        false => Err("Quoin sends your words only to LanguageTool on this computer. Its address starts with http://localhost.".into()),
    }
}

#[derive(Deserialize)]
struct Answer {
    matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    message: String,
    offset: usize,
    length: usize,
    #[serde(default)]
    replacements: Vec<Replacement>,
    rule: Rule,
}

#[derive(Deserialize)]
struct Replacement {
    #[serde(default)]
    value: String,
}

#[derive(Deserialize)]
struct Rule {
    id: String,
}

/// The paragraphs as LanguageTool takes them. What is not words is marked, so
/// that it is counted and not read.
fn annotated(paragraphs: &[&str]) -> Value {
    let mut parts = Vec::new();
    for paragraph in paragraphs {
        for (n, words) in paragraph.split(THING).enumerate() {
            if n > 0 {
                parts.push(json!({"markup": THING.to_string(), "interpretAs": "X"}));
            }
            if !words.is_empty() {
                parts.push(json!({"text": words}));
            }
        }
        parts.push(json!({"markup": "\n\n", "interpretAs": "\n\n"}));
    }
    json!({ "annotation": parts })
}

/// What `answer` says of each of `paragraphs`, which were sent together.
fn sorted(answer: Answer, paragraphs: &[&str]) -> Vec<Vec<Finding>> {
    let mut out: Vec<Vec<Finding>> = paragraphs.iter().map(|_| Vec::new()).collect();
    let mut starts = Vec::with_capacity(paragraphs.len());
    let mut at = 0;
    for paragraph in paragraphs {
        let long = paragraph.encode_utf16().count();
        starts.push((at, at + long));
        at += long + 2;
    }
    for m in answer.matches {
        let (from, to) = (m.offset, m.offset + m.length);
        let within = starts.iter().position(|(a, b)| *a <= from && to <= *b);
        let Some(n) = within.filter(|_| from < to) else {
            continue;
        };
        let start = starts[n].0;
        let units: Vec<u16> = paragraphs[n].encode_utf16().collect();
        // Nothing can be put in the place of what is not words.
        if units[from - start..to - start].contains(&(THING as u16)) {
            continue;
        }
        let said = m.replacements.into_iter().map(|r| r.value);
        out[n].push(Finding {
            from: from - start,
            to: to - start,
            why: m.message,
            instead: said.filter(|v| !v.is_empty()).take(5).collect(),
            rule: m.rule.id,
        });
    }
    out
}

/// The languages other than English that LanguageTool knows, by the codes that
/// it has for them. Some it only spells in one country's way.
const KNOWN: [(&str, &str); 28] = [
    ("ar", "ar"),
    ("be", "be"),
    ("br", "br"),
    ("ca", "ca-ES"),
    ("da", "da"),
    ("de", "de-DE"),
    ("de-at", "de-AT"),
    ("de-ch", "de-CH"),
    ("el", "el"),
    ("eo", "eo"),
    ("es", "es"),
    ("fa", "fa"),
    ("fr", "fr"),
    ("ga", "ga"),
    ("gl", "gl"),
    ("it", "it"),
    ("ja", "ja"),
    ("nl", "nl"),
    ("pl", "pl"),
    ("pt", "pt-PT"),
    ("pt-br", "pt-BR"),
    ("ro", "ro"),
    ("ru", "ru"),
    ("sk", "sk"),
    ("sl", "sl"),
    ("sv", "sv"),
    ("uk", "uk"),
    ("zh", "zh"),
];

/// LanguageTool's code for the language of a document.
fn known(language: &str) -> Option<&'static str> {
    let language = language.to_ascii_lowercase();
    let short = language.split('-').next().unwrap_or_default();
    let of = |tag: &str| KNOWN.iter().find(|(l, _)| *l == tag);
    Some(of(&language).or_else(|| of(short))?.1)
}

/// Asks LanguageTool about `paragraphs`, in a language by its code.
async fn ask(at: Url, language: &str, paragraphs: &[String]) -> Result<Vec<Vec<Finding>>, String> {
    let client = crate::zotero::client()
        .map_err(|_| "Quoin could not get ready to ask LanguageTool.".to_string())?;
    let mut out = Vec::new();
    let mut rest = paragraphs;
    while !rest.is_empty() {
        let mut size = 0;
        let many = rest
            .iter()
            .take_while(|p| {
                let first = size == 0;
                size += p.len() + 1;
                first || size < AT_A_TIME
            })
            .count();
        let (now, later) = rest.split_at(many);
        rest = later;
        let now: Vec<&str> = now.iter().map(String::as_str).collect();
        let form = [
            ("data", annotated(&now).to_string()),
            ("language", language.to_owned()),
            // Quoin spells English itself, and Typst sets the quotation
            // marks and dashes.
            (
                "disabledCategories",
                match language.starts_with("en") {
                    true => "TYPOS,TYPOGRAPHY",
                    false => "TYPOGRAPHY",
                }
                .to_owned(),
            ),
            // Each paragraph is asked about once, so nothing about how it
            // goes with the others, such as starting with the same word.
            ("mode", "allButTextLevelOnly".to_owned()),
        ];
        // An address writes its query as a form writes its fields.
        let body = Url::parse_with_params("http://localhost", &form)
            .ok()
            .and_then(|u| u.query().map(String::from))
            .unwrap_or_default();
        let answer = client
            .post(at.clone())
            .header("Content-Type", "application/x-www-form-urlencoded")
            // The first time, it reads its rules in, which takes a while.
            .timeout(Duration::from_secs(90))
            .body(body)
            .send()
            .await
            .map_err(|_| {
                "LanguageTool did not answer. Start it, and check its address in Preferences."
                    .to_string()
            })?;
        if !answer.status().is_success() {
            let said = answer.text().await.unwrap_or_default();
            let said: String = said.chars().take(200).collect();
            return Err(format!("LanguageTool would not check this: {said}"));
        }
        let answer: Answer = answer
            .json()
            .await
            .map_err(|_| "What answered at that address is not LanguageTool.".to_string())?;
        out.extend(sorted(answer, &now));
    }
    Ok(out)
}

/// What to look at again in each of `paragraphs`, with Quoin's own rules, or
/// with LanguageTool at `address`. `language` is the document's when that is
/// not English, which Quoin has no rules for.
#[tauri::command]
pub async fn check_grammar<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    english: English,
    paragraphs: Vec<String>,
    address: Option<String>,
    language: Option<String>,
) -> Result<Vec<Vec<Finding>>, String> {
    let code = match (&language, english) {
        (Some(other), _) => known(other),
        (None, English::British) => Some("en-GB"),
        (None, English::American) => Some("en-US"),
    };
    let Some(code) = code.filter(|_| address.is_some() || language.is_none()) else {
        return Ok(vec![Vec::new(); paragraphs.len()]);
    };
    // A list that cannot be read hides nothing; adding to it says why.
    let ignored = read_ignored(&crate::spell::root_of(&window, &documents)?).unwrap_or_default();
    let some = paragraphs.len().min(MOST);
    let found = match address {
        Some(address) => ask(server(&address)?, code, &paragraphs[..some]).await?,
        None => {
            let own = paragraphs[..some].to_vec();
            tauri::async_runtime::spawn_blocking(move || {
                own.iter()
                    .map(|p| quoin_grammar::check(english, p))
                    .collect()
            })
            .await
            .map_err(|e| e.to_string())?
        }
    };
    let left = |(all, paragraph): (Vec<Finding>, &String)| {
        let mut all = all;
        all.retain(|f| !ignored.contains(&name(paragraph, f)));
        all
    };
    Ok(found.into_iter().zip(&paragraphs).map(left).collect())
}

/// Leaves one finding alone from now on.
#[tauri::command]
pub fn ignore_grammar<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    paragraph: String,
    finding: Finding,
) -> Result<(), String> {
    let root = crate::spell::root_of(&window, &documents)?;
    ignore(&root, name(&paragraph, &finding))
}

/// Whether LanguageTool answers at `address`, or why not.
#[tauri::command]
pub async fn find_languagetool(address: String) -> Result<(), String> {
    let text = ["This is a test.".to_owned()];
    ask(server(&address)?, "en-GB", &text).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn only_this_computer_is_asked() {
        for fine in [
            "http://localhost:8081",
            "localhost:8081/",
            "127.0.0.1:8081/v2",
            "http://[::1]:8081/v2/check",
            " http://127.0.0.2 ",
        ] {
            let url = server(fine).unwrap();
            assert_eq!(url.path(), "/v2/check", "{fine}");
        }
        for wrong in [
            "https://api.languagetool.org",
            "http://localhost.example.org",
            "http://localhost@example.org",
            "http://192.168.1.4:8081",
            "http://0.0.0.0:8081",
            "file:///etc/passwd",
            "https://localhost:8081",
            "",
        ] {
            assert!(server(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn answers_go_back_to_their_paragraphs() {
        let paragraphs = ["🙂 A \u{fffc} here.", "He go home, he go."];
        let sent = annotated(&paragraphs);
        assert_eq!(sent["annotation"][1]["interpretAs"], "X");
        let first = paragraphs[0].encode_utf16().count() + 2;
        let one = |offset: usize, length: usize| json!({"message": "m", "offset": offset, "length": length, "replacements": [{"value": "goes"}], "rule": {"id": "R"}});
        let answer = json!({"matches": [one(first + 3, 2), one(5, 1), one(first - 3, 5)]});
        let out = sorted(serde_json::from_value(answer).unwrap(), &paragraphs);
        assert_eq!(out[0], []);
        assert_eq!(out[1].len(), 1);
        assert_eq!((out[1][0].from, out[1][0].to), (3, 5));
        assert_eq!(out[1][0].instead, ["goes"]);
    }

    /// Answers every request with `code` and `body`, and gives back what it was sent.
    fn stand_in(code: u16, body: String) -> (Url, std::sync::mpsc::Receiver<String>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server(&listener.local_addr().unwrap().to_string()).unwrap();
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut read = BufReader::new(stream.try_clone().unwrap());
                let mut long = 0;
                loop {
                    let mut line = String::new();
                    read.read_line(&mut line).unwrap();
                    let line = line.trim().to_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        long = n.trim().parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let mut form = vec![0; long];
                read.read_exact(&mut form).unwrap();
                sent.send(String::from_utf8(form).unwrap()).unwrap();
                let _ = write!(
                    stream,
                    "HTTP/1.0 {code} X\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (at, got)
    }

    fn run<T>(work: impl Future<Output = T>) -> T {
        tauri::async_runtime::block_on(work)
    }

    #[test]
    fn languagetool_is_asked_in_parts() {
        let text = vec!["a & b ".repeat(2_000), "é ".repeat(5_000), "Last.".into()];
        let one =
            json!({"matches": [{"message": "m", "offset": 0, "length": 1, "rule": {"id": "R"}}]});
        let (at, got) = stand_in(200, one.to_string());
        let found = run(ask(at, "en-US", &text)).unwrap();
        let found: Vec<usize> = found.iter().map(Vec::len).collect();
        assert_eq!(found, [1, 1, 0]);
        let sent: Vec<String> = got.try_iter().collect();
        assert_eq!(sent.len(), 2);
        let form = Url::parse(&format!("http://localhost/?{}", sent[0])).unwrap();
        let form: std::collections::HashMap<_, _> = form.query_pairs().into_owned().collect();
        assert_eq!(form["language"], "en-US");
        assert_eq!(form["mode"], "allButTextLevelOnly");
        let data: Value = serde_json::from_str(&form["data"]).unwrap();
        assert_eq!(data["annotation"][0]["text"], text[0]);
    }

    #[test]
    fn languagetool_reads_other_languages_and_spells_them() {
        for (language, code) in [
            ("fr", Some("fr")),
            ("fr-ca", Some("fr")),
            ("de", Some("de-DE")),
            ("pt-BR", Some("pt-BR")),
            ("he", None),
        ] {
            assert_eq!(known(language), code, "{language}");
        }
        for (language, left) in [("fr", "TYPOGRAPHY"), ("en-GB", "TYPOS,TYPOGRAPHY")] {
            let (at, got) = stand_in(200, r#"{"matches": []}"#.into());
            run(ask(at, language, &["Un.".into()])).unwrap();
            let form = Url::parse(&format!("http://localhost/?{}", got.recv().unwrap())).unwrap();
            let form: std::collections::HashMap<_, _> = form.query_pairs().into_owned().collect();
            assert_eq!(form["disabledCategories"], left);
        }
    }

    #[test]
    fn it_says_what_is_wrong_with_languagetool() {
        let text = ["One.".to_owned()];
        let why = |code, body: &str| {
            let (at, _got) = stand_in(code, body.into());
            run(ask(at, "en-GB", &text)).unwrap_err()
        };
        assert!(why(400, "Too long").ends_with("Too long"));
        assert!(why(200, "<p>Hello</p>").contains("is not LanguageTool"));
        // A page that sends its visitors elsewhere is not followed.
        assert!(why(302, "").starts_with("LanguageTool would not"));
        let shut = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server(&shut.local_addr().unwrap().to_string()).unwrap();
        drop(shut);
        let said = run(ask(at, "en-GB", &text)).unwrap_err();
        assert!(said.starts_with("LanguageTool did not answer."));
    }

    #[test]
    fn what_is_ignored_stays_with_the_document() {
        let dir = tempfile::tempdir().unwrap();
        let text = "He go home, and he go out.";
        let find = |from: usize| Finding {
            from,
            to: from + 2,
            why: String::new(),
            instead: Vec::new(),
            rule: "agreement".into(),
        };
        ignore(dir.path(), name(text, &find(3))).unwrap();
        ignore(dir.path(), name(text, &find(3))).unwrap();
        let kept = read_ignored(dir.path()).unwrap();
        assert_eq!(kept, HashSet::from(["agreement: He go home,".to_owned()]));
        assert!(!kept.contains(&name(text, &find(19))));

        // A list that cannot be read is not written over.
        let list = dir.path().join(IGNORED);
        fs::write(&list, b"agreement: caf\xe9 go\n").unwrap();
        let said = ignore(dir.path(), name(text, &find(19))).unwrap_err();
        assert!(said.starts_with(IGNORED), "{said}");
        assert_eq!(fs::read(&list).unwrap(), b"agreement: caf\xe9 go\n");
    }
}
