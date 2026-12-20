//! Owned share of document bodies, and the commonest locked items.
//!
//! Run with `cargo run --example stats -- tests/corpus/documents`.
//!
//! The second line of output assumes every function or value a document uses
//! from markup has been declared by its template or package (issue #56), to show
//! how much that step could win. Arguments must still be in the house subset.

use std::collections::BTreeMap;

use quoin_source::{BlockKind, Config, Document};

const KEYWORDS: &[&str] = &[
    "let", "set", "show", "import", "include", "if", "for", "while", "context", "return",
];

struct Totals {
    owned: usize,
    locked: usize,
    chips: usize,
    names: BTreeMap<String, usize>,
}

fn call_names(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    for (i, _) in src.match_indices('#') {
        let name: String = src[i + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect();
        let next = b.get(i + 1 + name.len()).copied();
        if !name.is_empty() && !name.contains('.') && !KEYWORDS.contains(&name.as_str()) {
            let _ = next;
            out.push(name);
        }
    }
    out
}

fn label(text: &str) -> String {
    text.trim_start_matches('#')
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '.' || *c == '_')
        .collect()
}

fn measure(dir: &str, declare_all: bool) -> (usize, Totals) {
    let mut t = Totals {
        owned: 0,
        locked: 0,
        chips: 0,
        names: BTreeMap::new(),
    };
    let mut files = 0;
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "typ"))
        .collect();
    paths.sort();
    for p in paths {
        let s = std::fs::read_to_string(&p).unwrap();
        let config = if declare_all {
            Config {
                template_functions: call_names(&s),
            }
        } else {
            Config::default()
        };
        let d = Document::open(s.clone(), config);
        files += 1;
        // The body starts at the first prose block, after any set-up.
        let Some(first) = d.blocks().iter().position(|b| {
            matches!(
                b.kind,
                BlockKind::Paragraph
                    | BlockKind::Heading(_)
                    | BlockKind::ListItem
                    | BlockKind::EnumItem
            )
        }) else {
            continue;
        };
        for b in &d.blocks()[first..] {
            if b.kind.is_owned() {
                let c: usize = b.locked.iter().map(|r| r.len()).sum();
                t.owned += b.range.len() - c;
                t.locked += c;
                t.chips += b.locked.len();
                for r in &b.locked {
                    *t.names.entry(label(&s[r.clone()])).or_insert(0) += 1;
                }
            } else {
                t.locked += b.range.len();
                *t.names.entry(label(&s[b.range.clone()])).or_insert(0) += 1;
            }
        }
    }
    (files, t)
}

fn main() {
    let dir = std::env::args().nth(1).expect("a folder of .typ files");
    for (declare_all, title) in [
        (false, "as built"),
        (true, "with every called function declared"),
    ] {
        let (files, t) = measure(&dir, declare_all);
        let share = 100.0 * t.owned as f64 / (t.owned + t.locked).max(1) as f64;
        println!(
            "{title}: {files} files, body owned {share:.1}%, {} inline chips",
            t.chips
        );
        let mut v: Vec<_> = t.names.into_iter().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.1));
        let top: Vec<String> = v.iter().take(15).map(|(n, c)| format!("{n} {c}")).collect();
        println!("  commonest locked: {}", top.join(", "));
    }
}
