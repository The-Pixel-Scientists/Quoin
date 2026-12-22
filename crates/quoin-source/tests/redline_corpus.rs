//! Every corpus document, edited as a writer might, still gives source with
//! no new mistakes in it, and its own text is all still there.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use quoin_source::{Config, Document, redline};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|e| e == "typ") {
            out.push(path);
        }
    }
}

/// Changes every ninth word, and leaves out every eleventh block.
fn edited(text: &str) -> String {
    let document = Document::open(text, Config::default());
    let mut out = String::new();
    for (i, block) in document.blocks().iter().enumerate() {
        let own = &text[block.range.clone()];
        if !block.kind.is_owned() {
            out.push_str(own);
        } else if i % 22 != 20 {
            let mut n = 0;
            for word in own.split_inclusive(' ') {
                n += 1;
                let plain = word.trim_end().chars().all(char::is_alphabetic) && word.len() > 1;
                out.push_str(if plain && n % 9 == 4 {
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
fn a_redline_never_breaks_a_document() {
    let mut all = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus"),
        &mut all,
    );
    assert!(all.len() > 50);
    let errors = |t: &str| Document::open(t, Config::default()).error_count();
    for path in all {
        let old = std::fs::read_to_string(&path).unwrap();
        let new = edited(&old);
        for (old, new) in [(&old, &new), (&new, &old), (&String::new(), &old)] {
            let out = redline(old, new, &HashSet::new());
            assert!(
                errors(&out.source) <= errors(new),
                "{}\n{:?}",
                path.display(),
                out.changes
                    .iter()
                    .find(|c| errors(&out.source[c.range.clone()]) > 0)
            );
            let mut rest = out.source.chars();
            assert!(
                new.chars().all(|c| rest.any(|r| r == c)),
                "{}",
                path.display()
            );
        }
    }
}
