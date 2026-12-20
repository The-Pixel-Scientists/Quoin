//! Times opening the largest corpus file repeated 20 times, and one keystroke.
//! Run with `cargo run --release --example speed` from the repository root.
use quoin_source::*;
use std::time::Instant;
fn main() {
    let mut v: Vec<String> = std::fs::read_dir("tests/corpus")
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            (p.extension()? == "typ").then(|| std::fs::read_to_string(p).unwrap())
        })
        .collect();
    v.sort_by_key(|s| s.len());
    let big = v.last().unwrap().clone();
    let rep = big.repeat(20);
    let t = Instant::now();
    for _ in 0..20 {
        let d = Document::open(rep.clone(), Config::default());
        std::hint::black_box(d.blocks().len());
    }
    println!(
        "{} KB doc: {:.2} ms per open",
        rep.len() / 1024,
        t.elapsed().as_secs_f64() * 1000.0 / 20.0
    );
    let mut d = Document::open(rep.clone(), Config::default());
    let at = d
        .blocks()
        .iter()
        .rev()
        .find(|b| b.kind == BlockKind::Paragraph)
        .unwrap()
        .range
        .end;
    let t = Instant::now();
    let p = d.insert_text(at, "x").unwrap();
    d.apply(&p).unwrap();
    println!(
        "one keystroke: {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
}
