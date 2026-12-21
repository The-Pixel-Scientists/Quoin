//! Issue #47, the latency budget (principle 5): after a keystroke the pages
//! must be ready within 100 ms on a typical document and 500 ms on the
//! largest. Every real document in tests/corpus/documents is opened, typed
//! into a few times part-way down, and timed from the new text arriving to
//! the changed pages being drawn as SVG. The median must meet the first
//! budget, and all of them joined into one long document the second.
//!
//! It runs only in an optimised build, as CI runs it, since a debug build
//! takes a minute and its times mean nothing:
//! `cargo test --profile speed -p quoin-compile --test latency -- --nocapture`.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use quoin_compile::{Compiler, Location};

mod common;
use common::{corpus, stand_alone};

const TYPICAL_MS: f64 = 100.0;
const WORST_MS: f64 = 500.0;
const KEYSTROKES: usize = 5;

/// Where the person types: the end of the first plain line past the middle.
fn typing_point(text: &str) -> usize {
    let mut at = text.len() / 2;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    let mut offset = at;
    for line in text[at..].split_inclusive('\n') {
        let trimmed = line.trim();
        let plain = !trimmed.is_empty()
            && !trimmed.starts_with(['#', '=', '-', '+', '/', '$', '`', ')', ']', '}', '<']);
        if plain {
            return offset + line.trim_end().len();
        }
        offset += line.len();
    }
    text.len()
}

/// Opens a stand-alone document, types into it and answers the slowest
/// keystroke in milliseconds with the number of pages.
fn time_typing(dir: &Path, text: &str) -> (f64, usize) {
    fs::write(dir.join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir).unwrap()).unwrap();
    let first = compiler.compile(&HashSet::new());
    let pages = first.pages.as_ref().map_or(0, Vec::len);
    let mut known: HashSet<String> = first
        .pages
        .iter()
        .flatten()
        .map(|p| p.hash.clone())
        .collect();

    let mut typed = text.to_string();
    let at = typing_point(text);
    let mut slowest = 0.0_f64;
    for (i, letter) in " quoin".chars().take(KEYSTROKES).enumerate() {
        typed.insert(at + i, letter);
        let start = Instant::now();
        compiler.set_source("main.typ", &typed).unwrap();
        let out = compiler.compile(&known);
        slowest = slowest.max(start.elapsed().as_secs_f64() * 1000.0);
        known.extend(out.pages.iter().flatten().map(|p| p.hash.clone()));
    }
    (slowest, pages)
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timed only in an optimised build")]
fn every_corpus_document_redraws_within_budget() {
    let root = std::env::temp_dir().join(format!("quoin-latency-{}", std::process::id()));
    let mut times: Vec<f64> = Vec::new();
    let mut everything = String::new();

    for (name, text) in &corpus() {
        let dir = root.join(name.trim_end_matches(".typ"));
        fs::create_dir_all(&dir).unwrap();
        let Some(text) = stand_alone(&dir, text) else {
            eprintln!("    left out: {name} needs files the corpus does not keep");
            continue;
        };
        let (ms, pages) = time_typing(&dir, &text);
        eprintln!(
            "{ms:7.1} ms  {pages:>4} pages  {:>4} KB  {name}",
            text.len() / 1024
        );
        times.push(ms);
        everything.push_str(&text);
        everything.push_str("\n#pagebreak()\n");
    }

    // The worst case: every document above as one long book, larger than
    // anything in the corpus on its own.
    let dir = root.join("all");
    fs::create_dir_all(&dir).unwrap();
    let (worst, pages) = time_typing(&dir, &everything);
    eprintln!(
        "{worst:7.1} ms  {pages:>4} pages  {:>4} KB  all of the above in one document",
        everything.len() / 1024
    );
    let _ = fs::remove_dir_all(&root);

    assert!(
        times.len() >= 15,
        "only {} documents could be timed",
        times.len()
    );
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    eprintln!(
        "median {median:.1} ms over {} documents, worst {worst:.1} ms",
        times.len()
    );
    assert!(
        median < TYPICAL_MS,
        "median {median:.0} ms is over {TYPICAL_MS} ms"
    );
    assert!(
        worst < WORST_MS,
        "the whole corpus as one document took {worst:.0} ms, over {WORST_MS} ms"
    );
}
