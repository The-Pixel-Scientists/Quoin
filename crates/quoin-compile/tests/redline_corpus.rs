//! Real documents, edited as a writer might, still compile with the changes
//! marked. Run with the export tests, since it needs the same slow set-up.

mod common;

use std::collections::HashSet;

use common::{corpus, stand_alone};
use quoin_compile::{Compiler, Location};
use quoin_source::{Config, Document, redline};

/// Changes every ninth word, and leaves out every eleventh block.
fn edited(text: &str) -> String {
    let document = Document::open(text, Config::default());
    let mut out = String::new();
    for (i, block) in document.blocks().iter().enumerate() {
        let own = &text[block.range.clone()];
        if !block.kind.is_owned() {
            out.push_str(own);
        } else if i % 22 != 20 {
            for (n, word) in own.split_inclusive(' ').enumerate() {
                let plain = word.trim_end().chars().all(char::is_alphabetic) && word.len() > 1;
                out.push_str(if plain && n % 9 == 3 {
                    "changed "
                } else {
                    word
                });
            }
        }
    }
    out
}

#[test]
#[ignore = "slow; CI runs it with the exports"]
fn real_documents_compile_with_their_changes_marked() {
    let work = std::env::temp_dir().join(format!("quoin-redline-{}", std::process::id()));
    let (mut tried, mut failed) = (0, Vec::new());
    for (name, text) in corpus() {
        let dir = work.join(name.trim_end_matches(".typ"));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(text) = stand_alone(&dir, &text) else {
            continue;
        };
        let mut compiler = Compiler::open(&Location::find(&dir).unwrap()).unwrap();
        for (old, new) in [
            (&edited(&text), &text),
            (&text, &edited(&text)),
            (&String::new(), &text),
        ] {
            compiler.set_source("main.typ", new).unwrap();
            if compiler.compile(&HashSet::new()).pages.is_none() {
                continue; // the edit took out something the rest needs
            }
            tried += 1;
            let line = redline(old, new, &HashSet::new());
            compiler.set_source("main.typ", &line.source).unwrap();
            let out = compiler.compile(&HashSet::new());
            if out.pages.is_none() {
                failed.push(format!("{name}: {:?}", out.diagnostics.first()));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "{tried} redlines, {} not drawn at once\n{}",
        failed.len(),
        failed.join("\n")
    );
    // Quoin draws those again without the change at fault.
    assert!(tried > 30 && failed.len() * 10 <= tried, "{failed:#?}");
}
