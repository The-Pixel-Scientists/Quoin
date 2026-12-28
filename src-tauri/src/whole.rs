// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a file needs to know of the rest of the document (issue #212). The
//! visual editor holds one file; a book is written in several.

use std::collections::HashSet;

use quoin_source::{
    Apart, Config, DocSettings, Nameless, PageSets, Running, Section, Target, reads,
};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::chapters::imported_only;
use crate::document::Documents;
use crate::editor::EditorDoc;
use crate::search::is_writing;
use crate::zotero::made_of;

/// A name in another file, for a cross-reference to point at.
#[derive(Debug, Serialize, PartialEq)]
pub struct Named {
    pub file: String,
    #[serde(flatten)]
    pub target: Target,
}

/// Something in a file that a reference could point at, but for a name.
#[derive(Debug, Serialize, PartialEq)]
pub struct Unnamed {
    pub file: String,
    #[serde(flatten)]
    pub part: Nameless,
}

/// A heading of the document, by the file it is in.
#[derive(Debug, Serialize, PartialEq)]
pub struct Headed {
    pub file: String,
    #[serde(flatten)]
    pub section: Section,
}

/// The settings of the document, where it is another file that holds them.
#[derive(Debug, Serialize, PartialEq)]
pub struct Main {
    pub settings: DocSettings,
    pub running: Running,
}

/// A file of the document's design, with what it sets for every page.
#[derive(Debug, Serialize, PartialEq)]
pub struct Design {
    pub file: String,
    #[serde(flatten)]
    pub pages: PageSets,
}

/// The document around one of its files.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Rest {
    /// How many other files it is written in.
    pub files: usize,
    /// The words in them.
    pub words: usize,
    /// Which of those are no part of the text itself.
    pub apart: Apart,
    /// The names in them, in the order of the document.
    pub targets: Vec<Named>,
    /// What could be pointed at in every file, the one asked about too.
    pub nameless: Vec<Unnamed>,
    /// The headings in the other files, in the order of the document.
    pub sections: Vec<Headed>,
    /// The other file that holds the list of references.
    pub bibliography: Option<String>,
    /// Missing in the main file itself, and in one the document does not use.
    pub main: Option<Main>,
    /// The first file it imports that sets something for every page.
    pub design: Option<Design>,
}

fn design(parts: &[(String, String)], imported: &HashSet<String>) -> Option<Design> {
    parts.iter().find_map(|(file, source)| {
        let pages = reads(source).pages;
        (imported.contains(file) && pages != PageSets::default()).then(|| Design {
            file: file.clone(),
            pages,
        })
    })
}

/// The document around `writing`, whose main file is `main`. Each file is
/// read with the names `config` holds, as it is when it is on screen, or
/// its words would count differently from there.
fn rest(main: &str, writing: &str, parts: Vec<(String, String)>, config: &Config) -> Rest {
    let imported = imported_only(parts.iter().map(|(f, s)| (f.as_str(), s.as_str())));
    let mut out = Rest {
        design: design(&parts, &imported),
        ..Rest::default()
    };
    for (file, source) in parts {
        let opened = EditorDoc::with(&source, config.clone());
        let doc = opened.document();
        if !imported.contains(&file) && is_writing(&file) {
            out.nameless
                .extend(doc.nameless().into_iter().map(|part| Unnamed {
                    file: file.clone(),
                    part,
                }));
        }
        if file == writing {
            continue;
        }
        if file == main {
            out.main = Some(Main {
                settings: doc.doc_settings(),
                running: doc.running(),
            });
        }
        if reads(&source).bibliography {
            out.bibliography.get_or_insert_with(|| file.clone());
        }
        if !is_writing(&file) || imported.contains(&file) {
            continue;
        }
        out.files += 1;
        let counts = doc.counts();
        out.words += counts.words;
        out.apart += counts.apart;
        let sections = doc.sections(&doc.counted()).into_iter();
        out.sections.extend(sections.map(|section| Headed {
            file: file.clone(),
            section,
        }));
        out.targets
            .extend(doc.targets().into_iter().map(|target| Named {
                file: file.clone(),
                target,
            }));
    }
    out
}

/// What the rest of the document says, for the file at `path`.
#[tauri::command]
pub async fn rest_of_document<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
) -> Result<Rest, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let (main, parts, config) = {
            let open = open.lock().map_err(|e| e.to_string())?;
            let main = open.location.main.clone();
            let text = |file: &str| open.compiler.source(file);
            let mut parts = made_of(&main, &text);
            if !parts.iter().any(|(f, _)| *f == path) {
                // A document of its own beside the open one.
                parts = made_of(&path, &text);
            }
            (main, parts, open.config())
        };
        // Read with the document let go, so that nobody's typing waits.
        Ok(rest(&main, &path, parts, &config))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(writing: &str, files: &[(&str, &str)]) -> Rest {
        let text = |f: &str| {
            files
                .iter()
                .find(|(name, _)| *name == f)
                .map(|(_, s)| s.to_string())
        };
        rest(
            "main.typ",
            writing,
            made_of("main.typ", &text),
            &Config::default(),
        )
    }

    const BOOK: &[(&str, &str)] = &[
        (
            "main.typ",
            "#import \"template/lib.typ\": look\n#set document(title: \"Tides\")\n#set page(numbering: \"1\")\n\nA short start.\n\n#include \"chapters/one.typ\"\n\n#include \"chapters/two.typ\"\n",
        ),
        ("chapters/one.typ", "= One <one>\n\nTwo words.\n"),
        (
            "chapters/two.typ",
            "= Two <two>\n\n#bibliography(\"/refs.bib\")\n",
        ),
        (
            "template/lib.typ",
            "#let look(body) = [Many words here <lib>]\n",
        ),
        ("notes.typ", "= Not in it <notes>\n"),
    ];

    #[test]
    fn a_chapter_knows_the_document_it_is_in() {
        let rest = around("chapters/one.typ", BOOK);
        assert_eq!((rest.files, rest.words), (2, 4));
        let names: Vec<_> = rest
            .targets
            .iter()
            .map(|n| (n.file.as_str(), n.target.name.as_str()))
            .collect();
        assert_eq!(names, [("chapters/two.typ", "two")]);
        // Its own come too, with those of the rest.
        let around = |main: &str| {
            let two = "= Two\n\n$ x $\n".to_string();
            let main = main.to_string();
            let parts = vec![("main.typ".into(), main), ("two.typ".into(), two)];
            let made = super::rest("main.typ", "two.typ", parts, &Config::default()).nameless;
            made.into_iter()
                .map(|n| (n.file, n.part.kind, n.part.block))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            around("= One\n\n#include \"two.typ\"\n"),
            [
                ("main.typ".to_string(), "heading", 0),
                ("two.typ".to_string(), "heading", 0),
                ("two.typ".to_string(), "equation", 2),
            ]
        );
        assert_eq!(rest.bibliography.as_deref(), Some("chapters/two.typ"));
        let main = rest.main.unwrap();
        assert_eq!(main.settings.title.as_deref(), Some("Tides"));
        assert_eq!(main.running.numbers.as_deref(), Some("\"1\""));
    }

    #[test]
    fn words_in_a_declared_function_count_from_everywhere() {
        let source = "#import \"/template/lib.typ\": *\n\n#aside[Four words in here.]\n";
        let mut config = Config::default();
        config
            .add_declarations("[editor]\nfunctions = [\"aside\"]\n")
            .unwrap();
        let parts = || vec![("one.typ".to_string(), source.to_string())];
        let words = |config: &Config| rest("main.typ", "main.typ", parts(), config).words;
        let on_screen = EditorDoc::with(source, config.clone());
        assert_eq!(on_screen.document().counts().words, 4);
        assert_eq!((words(&config), words(&Config::default())), (4, 0));
    }

    #[test]
    fn the_main_file_knows_its_chapters_in_their_order() {
        let rest = around("main.typ", BOOK);
        let names: Vec<_> = rest.targets.iter().map(|n| &n.target.name).collect();
        assert_eq!(names, ["one", "two"]);
        let heads: Vec<_> = (rest.sections.iter())
            .map(|h| (&h.file[..], &h.section.text[..], h.section.nth))
            .collect();
        let both = [
            ("chapters/one.typ", "One", 0),
            ("chapters/two.typ", "Two", 0),
        ];
        assert_eq!(heads, both);
        assert_eq!((rest.files, rest.words, rest.main), (2, 4, None));
        // One written in a single file has nothing around it.
        assert_eq!(
            around("main.typ", &[("main.typ", "Words.")]),
            Rest::default()
        );
    }

    #[test]
    fn what_the_design_sets_for_the_pages_is_known_and_its_words_are_not_counted() {
        let rest = around(
            "main.typ",
            &[
                (
                    "main.typ",
                    "#import \"look.typ\": look\n#show: look\n\nWords.\n",
                ),
                (
                    "look.typ",
                    "Not printed.\n\n#let look(body) = {\n  set page(paper: \"a5\", header: none, footer: context counter(page).display())\n  body\n}\n",
                ),
            ],
        );
        let design = rest.design.unwrap();
        assert_eq!(design.file, "look.typ");
        let pages = PageSets {
            header: false,
            footer: true,
            numbers: true,
        };
        assert_eq!((design.pages, rest.files, rest.words), (pages, 0, 0));
        // One that only sets the paper has nothing to say here.
        let plain = &[
            ("main.typ", "#import \"look.typ\": look\n\nWords.\n"),
            (
                "look.typ",
                "#let look(body) = {\n  set page(paper: \"a5\")\n  body\n}\n",
            ),
        ];
        assert_eq!(around("main.typ", plain).design, None);
    }
}
