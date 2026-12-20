//! Owned share of document bodies, and the commonest locked items.
//! Run with `cargo run --example stats -- tests/corpus`.
use quoin_source::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let (mut bo, mut bl, mut files, mut with_body, mut chips) = (0usize, 0usize, 0, 0, 0usize);
    let mut kinds = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "typ") {
            continue;
        }
        let s = std::fs::read_to_string(&p).unwrap();
        let d = Document::open(s.clone(), Config::default());
        files += 1;
        // body = from first owned non-break block on
        let first = d.blocks().iter().position(|b| {
            matches!(
                b.kind,
                BlockKind::Paragraph
                    | BlockKind::Heading(_)
                    | BlockKind::ListItem
                    | BlockKind::EnumItem
            )
        });
        if let Some(f) = first {
            with_body += 1;
            for b in &d.blocks()[f..] {
                let n = b.range.len();
                if b.kind.is_owned() {
                    let c: usize = b.locked.iter().map(|r| r.len()).sum();
                    bo += n - c;
                    bl += c;
                    chips += b.locked.len();
                    for r in &b.locked {
                        let t = &s[r.clone()];
                        let name: String = t
                            .trim_start_matches('#')
                            .chars()
                            .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '.')
                            .collect();
                        *kinds.entry(name).or_insert(0) += 1;
                    }
                } else {
                    bl += n;
                    let t = &s[b.range.clone()];
                    let name: String = t
                        .trim_start_matches('#')
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '.')
                        .collect();
                    *kinds.entry(name).or_insert(0) += 1;
                }
            }
        }
    }
    println!(
        "files {files}, with body {with_body}, body owned {:.1}% , chips {chips}",
        100.0 * bo as f64 / (bo + bl) as f64
    );
    let mut v: Vec<_> = kinds.into_iter().collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    println!("{:?}", &v[..v.len().min(25)]);
}
