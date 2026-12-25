//! The real-document corpus, each document made to stand alone: imports
//! and includes dropped, pictures and references stood in for, and any
//! name the file needs from elsewhere stubbed. Shared by the latency and
//! export tests.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Compiler, Location};

#[allow(dead_code)]
pub fn corpus() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/documents");
    let mut docs: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let path = e.ok()?.path();
            (path.extension()? == "typ").then(|| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(&path).unwrap())
            })
        })
        .collect();
    docs.sort();
    docs
}

#[allow(dead_code)]
/// The corpus keeps single files from larger projects, so their templates,
/// packages and pictures are missing. To time real text, imports and
/// template rules are dropped and each name they would have given is stood
/// in for by a function that shows the content passed to it. Documents that
/// still will not compile are left out of the budget, and said so.
pub fn stand_alone(dir: &Path, text: &str) -> Option<String> {
    let body: String = text
        .split_inclusive('\n')
        .filter(|line| {
            let t = line.trim_start();
            !(t.starts_with("#import ") || t.starts_with("#include ") || t.starts_with("#show: "))
        })
        .collect::<String>()
        // Pictures and references point outside the single file kept.
        .replace("image(", "stand-in-image(")
        .replace("bibliography(", "stand-in(");
    let mut stubs = String::from(concat!(
        "#let stand-in(..args) = none\n",
        "#let stand-in-image(..args) = rect(width: 6cm, height: 4cm, fill: luma(225))\n",
        "#show ref: it => text(fill: blue)[(see #str(it.target))]\n",
        "#show cite: it => [(#str(it.key))]\n",
    ));
    for _ in 0..80 {
        let candidate = format!("{stubs}{body}");
        fs::write(dir.join("main.typ"), &candidate).unwrap();
        let mut compiler = Compiler::open(&Location::find(dir).unwrap()).unwrap();
        let out = compiler.compile(&HashSet::new());
        if out.pages.as_ref().is_some_and(|p| !p.is_empty()) {
            return Some(candidate);
        }
        let first = out.diagnostics.first()?;
        let name = first.message.strip_prefix("unknown variable: ")?;
        stubs.push_str(&format!(
            "#let {name}(..args) = args.pos().filter(x => type(x) == content).join()\n"
        ));
    }
    None
}

/// Puts each template Quoin ships, filled in with its example, in a folder
/// of its own under `root`. Answers their names, folders and text.
#[allow(dead_code)] // The Word and LaTeX tests do not use it.
pub fn templates(root: &Path) -> Vec<(String, PathBuf, String)> {
    let starters = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/starters");
    let mut out = Vec::new();
    for entry in fs::read_dir(&starters).unwrap() {
        let from = entry.unwrap().path();
        if !from.join("template").is_dir() {
            continue;
        }
        let name = from.file_name().unwrap().to_string_lossy().into_owned();
        let dir = root.join(format!("template-{name}"));
        fs::create_dir_all(dir.join("template")).unwrap();
        for file in ["lib.typ", "look.toml", "typst.toml"] {
            let file = Path::new("template").join(file);
            fs::copy(from.join(&file), dir.join(&file)).unwrap();
        }
        fs::copy(starters.join("kit.typ"), dir.join("template/kit.typ")).unwrap();
        let text = fs::read_to_string(from.join("example.typ")).unwrap();
        fs::write(dir.join("main.typ"), &text).unwrap();
        out.push((name, dir, text));
    }
    out.sort();
    assert!(out.len() >= 7, "only {} templates", out.len());
    out
}
