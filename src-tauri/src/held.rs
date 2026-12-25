// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was copied in Quoin itself (issue #339), and what it takes to paste
//! it whole in another file of the document: the way to its pictures from
//! there, and the functions it uses.

use std::collections::{BTreeMap, HashSet};

use quoin_compile::is_typsts;
use quoin_source::{Config, Document, EACH_FUNCTION, MARKS, files_named, named_in, names_used};
use serde::Deserialize;

use crate::chapters::named_from;
use crate::editor::Needs;
use crate::zotero::{from_root, made_of};

/// The blocks it is in, as they were then, and which part of them it is.
#[derive(Debug, Clone, Deserialize)]
pub struct Held {
    /// The file it was copied in, from the document's folder.
    pub file: String,
    pub source: String,
    pub from: usize,
    pub to: usize,
    /// The names in the document now.
    #[serde(skip)]
    pub known: HashSet<String>,
    /// The names in the chapters that come along.
    #[serde(skip)]
    pub reached: HashSet<String>,
    /// What to bring in from which files, where it goes.
    #[serde(skip)]
    pub imports: Vec<(String, Vec<String>)>,
    /// Whether it uses something that only the other file has.
    #[serde(skip)]
    pub stays: bool,
}

impl Held {
    /// Has it ready for the file at `path`. `text` gives the document's files.
    pub fn go_to(&mut self, path: &str, text: &impl Fn(&str) -> Option<String>) {
        for (_, written, _) in files_named(&self.source).iter().filter(|f| f.2) {
            let file = from_root(&self.file, written);
            for (_, source) in file.map_or(Vec::new(), |f| made_of(&f, text)) {
                let doc = Document::open(source, Config::default());
                self.reached.extend(doc.labels());
            }
        }
        if self.file == path {
            return;
        }
        for (at, written, include) in files_named(&self.source).into_iter().rev() {
            let Some(file) = from_root(&self.file, &written) else {
                continue;
            };
            // A file that is in itself stops the pages.
            if include && made_of(&file, text).iter().any(|(f, _)| f == path) {
                self.stays = true;
            }
            if written.starts_with('/') {
                continue;
            }
            let now = quoin_source::quote(&named_from(path, &file));
            for end in [&mut self.from, &mut self.to] {
                if *end >= at.end {
                    *end = *end + now.len() - at.len();
                }
            }
            self.source.replace_range(at, &now);
        }
        let (Some(there), Some(here)) = (text(&self.file), text(path)) else {
            self.stays = true;
            return;
        };
        let (there, here) = (named_in(&there), named_in(&here));
        let has =
            |name: &String| here.own.contains(name) || here.imported.iter().any(|(n, _)| n == name);
        let from = |file: &String| from_root(&self.file, file).unwrap_or_else(|| file.clone());
        let mut bring: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut more = false;
        for name in names_used(&self.source).into_iter().filter(|n| !has(n)) {
            if let Some((_, file)) = there.imported.iter().find(|(n, _)| *n == name) {
                bring.entry(from(file)).or_default().push(name);
            } else if there.own.contains(&name) {
                self.stays = true;
            } else {
                more |= !there.all_of.is_empty() && !is_typsts(&name);
            }
        }
        let all_here: Vec<_> = here
            .all_of
            .iter()
            .filter_map(|f| from_root(path, f))
            .collect();
        for file in there.all_of.iter().filter(|_| more).map(from) {
            if !all_here.contains(&file) && !here.all_of.contains(&file) {
                bring.insert(file, vec!["*".into()]);
            }
        }
        self.imports = bring.into_iter().collect();
    }

    /// Which of the functions Quoin brings it uses.
    pub fn needs(&self) -> Vec<Needs> {
        let used = names_used(&self.source);
        let mut out = Vec::new();
        if used.contains(EACH_FUNCTION) {
            out.push(Needs::Each);
        } else if quoin_source::DATA_FUNCTIONS
            .iter()
            .any(|f| used.contains(*f))
        {
            out.push(Needs::Data);
        }
        if MARKS.iter().any(|f| used.contains(*f)) {
            out.push(Needs::Index(&MARKS));
        }
        for list in [&["index-list"], &["glossary-list"]] {
            if used.contains(list[0]) {
                out.push(Needs::Index(list));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Edit, EditorDoc};

    const FILES: [(&str, &str); 4] = [
        (
            "main.typ",
            "#import \"/quoin-data.typ\": data-value\n#import \"looks/house.typ\": *\n#let mine = [m]\n\nOne.\n\n#figure(image(\"assets/a.png\"), caption: [Cap]) <fig:a>\n\nSo #data-value(\"d.json\", \"a\") is #lead[it].\n\nSee @two.\n\n// To do\n\n#include \"chapters/two.typ\"\n\n#mine\n",
        ),
        ("chapters/one.typ", "= One\n\nWords.\n"),
        (
            "chapters/two.typ",
            "= Two <two>\n\n#include \"../three.typ\"\n",
        ),
        ("three.typ", "Three.\n"),
    ];

    /// What is from `from` to the end of `to` in the main file, pasted at
    /// the end of the file at `path`.
    fn pasted(path: &str, from: &str, to: &str) -> Result<String, String> {
        let text = |file: &str| {
            let found = FILES.iter().find(|(f, _)| *f == file);
            found.map(|(_, s)| (*s).to_string())
        };
        let main = FILES[0].1;
        let (from, to) = (main.find(from).unwrap(), main.find(to).unwrap() + to.len());
        let mut edit: Edit = serde_json::from_value(serde_json::json!({
            "op": "pasteHeld", "at": text(path).unwrap().trim_end().len(),
            "held": {"file": "main.typ", "source": main[from..to], "from": 0, "to": to - from},
        }))
        .unwrap();
        edit.held_mut().unwrap().go_to(path, &text);
        let mut doc = EditorDoc::with(&text(path).unwrap(), Config::default());
        Ok(doc.edit(&edit)?.source)
    }

    #[test]
    fn a_chapter_gets_what_was_copied_in_the_main_file() {
        assert_eq!(
            pasted("chapters/one.typ", "#figure", "[it].").unwrap(),
            "#import \"/looks/house.typ\": *\n#import \"/quoin-data.typ\": data-value, data-table, data-chart\n\n= One\n\nWords.\n\n#figure(image(\"../assets/a.png\"), caption: [Cap]) <fig:a>\n\nSo #data-value(\"d.json\", \"a\") is #lead[it].\n"
        );
        // Another chapter and a comment go along.
        assert_eq!(
            pasted("chapters/one.typ", "// To do", "two.typ\"").unwrap(),
            "= One\n\nWords.\n\n// To do\n\n#include \"two.typ\"\n"
        );
        // Not in itself, and not without what only the other file has.
        for path in ["chapters/two.typ", "three.typ"] {
            assert!(pasted(path, "#include", "two.typ\"").is_err(), "{path}");
        }
        assert!(pasted("chapters/one.typ", "#mine", "#mine").is_err());
        assert!(pasted("main.typ", "#mine", "#mine").is_ok());
        // What it refers to can be in a chapter that comes back with it.
        assert!(pasted("chapters/one.typ", "See", "two.typ\"").is_ok());
        assert!(pasted("chapters/one.typ", "See", "@two").is_err());
    }

    #[test]
    fn every_function_it_uses_is_brought() {
        let held = Held {
            file: "a.typ".into(),
            source: "#data-chart(\"a.csv\") #index-mark[b]\n\n#index-list()\n".into(),
            from: 0,
            to: 1,
            known: HashSet::new(),
            reached: HashSet::new(),
            imports: Vec::new(),
            stays: false,
        };
        assert_eq!(
            held.needs(),
            [
                Needs::Data,
                Needs::Index(&MARKS),
                Needs::Index(&["index-list"])
            ]
        );
    }
}
