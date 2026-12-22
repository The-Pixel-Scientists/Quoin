//! Joining two copies of a document's comments (`.quoin/comments.json`).
//!
//! Where each comment sits is written again with every save, so as lines of
//! text two copies nearly always clash, and nobody could settle that by eye.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Comments {
    #[serde(default)]
    format: Value,
    #[serde(default)]
    threads: Vec<Thread>,
    /// Whatever a later Quoin keeps here as well.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// One thread, its fields in the order the interface writes them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Thread {
    id: String,
    #[serde(flatten)]
    place: Place,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolved: Option<Value>,
    #[serde(default)]
    messages: Vec<Message>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// The words a thread is on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Place {
    #[serde(default)]
    file: Value,
    #[serde(default)]
    quote: Value,
    #[serde(default)]
    prefix: Value,
    #[serde(default)]
    suffix: Value,
    #[serde(default)]
    near: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Message {
    #[serde(default)]
    author: Value,
    #[serde(default)]
    at: Value,
    #[serde(default)]
    text: Value,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// Every comment and reply either side has, without those either took out.
/// Nothing when a copy cannot be read, which leaves the choice to the person.
pub fn join(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let read = |text: &str| -> Option<Comments> {
        if text.trim().is_empty() {
            return Some(Comments::default());
        }
        serde_json::from_str(text).ok()
    };
    let (base, mut ours, theirs) = (read(base)?, read(ours)?, read(theirs)?);
    let in_base = |id: &str| base.threads.iter().find(|t| t.id == id);
    // Taken out by one side: it stays out, unless the other has said more.
    let still_wanted = |t: &Thread| in_base(&t.id).is_none_or(|b| b.messages != t.messages);

    ours.threads.retain_mut(
        |mine| match theirs.threads.iter().find(|t| t.id == mine.id) {
            Some(other) => {
                merge(mine, other, in_base(&mine.id));
                true
            }
            None => still_wanted(mine),
        },
    );
    for other in theirs.threads {
        if !ours.threads.iter().any(|t| t.id == other.id) && still_wanted(&other) {
            ours.threads.push(other);
        }
    }
    let mut text = serde_json::to_string_pretty(&ours).ok()?;
    text.push('\n');
    Some(text)
}

fn merge(mine: &mut Thread, other: &Thread, base: Option<&Thread>) {
    if let Some(base) = base {
        if mine.place == base.place {
            mine.place = other.place.clone();
        }
        if mine.resolved == base.resolved {
            mine.resolved = other.resolved.clone();
        }
    }
    let was = |m: &Message| base.is_some_and(|b| b.messages.contains(m));
    mine.messages
        .retain(|m| other.messages.contains(m) || !was(m));
    for message in &other.messages {
        if !mine.messages.contains(message) && !was(message) {
            mine.messages.push(message.clone());
        }
    }
    // Times are written the same way everywhere, so they sort as text.
    mine.messages
        .sort_by(|a, b| a.at.as_str().cmp(&b.at.as_str()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn message(who: &str, at: u32) -> Value {
        json!({ "author": who, "at": format!("2026-12-22T10:{at:02}:00.000Z"), "text": format!("{who} at {at}") })
    }

    fn thread(id: &str, near: u32, messages: &[Value]) -> Value {
        json!({ "id": id, "file": "main.typ", "quote": id, "prefix": "", "suffix": "", "near": near, "messages": messages })
    }

    fn file(threads: &[Value]) -> String {
        json!({ "format": 1, "threads": threads }).to_string()
    }

    fn told(joined: &str) -> Vec<(String, Vec<String>)> {
        let all: Value = serde_json::from_str(joined).unwrap();
        let list = |v: &Value| v.as_array().unwrap().clone();
        list(&all["threads"])
            .iter()
            .map(|t| {
                let said = list(&t["messages"]);
                (
                    t["id"].as_str().unwrap().into(),
                    said.iter()
                        .map(|m| m["text"].as_str().unwrap().into())
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn comments_and_replies_from_both_are_kept() {
        let first = message("Ada", 1);
        let base = file(&[thread("one", 5, std::slice::from_ref(&first))]);
        let ours = file(&[
            thread("one", 9, &[first.clone(), message("Ada", 4)]),
            thread("two", 20, &[message("Ada", 5)]),
        ]);
        let theirs = file(&[
            thread("one", 7, &[first, message("Ben", 2)]),
            thread("three", 1, &[message("Ben", 3)]),
        ]);
        let joined = join(&base, &ours, &theirs).unwrap();
        let expected = [
            ("one", vec!["Ada at 1", "Ben at 2", "Ada at 4"]),
            ("two", vec!["Ada at 5"]),
            ("three", vec!["Ben at 3"]),
        ];
        let expected = expected.map(|(id, said)| {
            let said: Vec<String> = said.into_iter().map(String::from).collect();
            (id.to_string(), said)
        });
        assert_eq!(told(&joined), expected);
        // In the order the interface writes, so git shows no more than changed.
        let at = |key: &str| joined.find(&format!("\"{key}\"")).unwrap();
        assert!(at("format") < at("threads") && at("id") < at("quote"));
        assert!(at("near") < at("messages") && at("author") < at("text"));
    }

    #[test]
    fn what_one_side_took_out_stays_out() {
        let (first, second) = (message("Ada", 1), message("Ada", 2));
        let base = file(&[
            thread("gone", 1, std::slice::from_ref(&first)),
            thread("answered", 2, std::slice::from_ref(&second)),
        ]);
        let ours = file(&[]);
        let theirs = file(&[
            thread("gone", 3, &[first]),
            thread("answered", 4, &[second, message("Ben", 3)]),
        ]);
        for joined in [join(&base, &ours, &theirs), join(&base, &theirs, &ours)] {
            let left = told(&joined.unwrap());
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].0, "answered");
        }
    }

    #[test]
    fn a_thread_settled_by_either_is_settled() {
        let mut settled = thread("one", 5, &[message("Ada", 1)]);
        settled["resolved"] = json!(true);
        let open = thread("one", 5, &[message("Ada", 1)]);
        let moved = thread("one", 8, &[message("Ada", 1)]);
        let base = file(&[open]);
        for (a, b) in [(&settled, &moved), (&moved, &settled)] {
            let joined = join(
                &base,
                &file(std::slice::from_ref(a)),
                &file(std::slice::from_ref(b)),
            );
            let all: Value = serde_json::from_str(&joined.unwrap()).unwrap();
            assert_eq!(all["threads"][0]["resolved"], true);
            assert_eq!(all["threads"][0]["near"], 8);
        }
    }

    #[test]
    fn a_file_that_is_no_list_is_left_to_the_person() {
        assert_eq!(join("", "{", &file(&[])), None);
        assert_eq!(join("", "{\"threads\":[{}]}", &file(&[])), None);
    }
}
