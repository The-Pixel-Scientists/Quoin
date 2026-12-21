//! Every corpus document makes a Word file whose parts are well-formed
//! XML (#24), and LaTeX whose braces balance (#25). Word and TeX both
//! refuse a file over one stray character, so this checks the writers
//! against real documents rather than tidy examples. CI runs it with
//! `cargo test --test writers_corpus -- --ignored`.

use std::fs;
use std::io::Read;

use quoin_compile::{Compiler, ExportFormat, Location};

mod common;
use common::{corpus, stand_alone};

#[test]
#[ignore = "compiles the whole corpus; CI runs it in the export job"]
fn the_corpus_exports_to_well_formed_word_and_latex() {
    let work = std::env::temp_dir().join(format!("quoin-word-corpus-{}", std::process::id()));
    let mut written = 0;
    for (name, text) in &corpus() {
        let dir = work.join(name.trim_end_matches(".typ"));
        fs::create_dir_all(&dir).unwrap();
        let Some(text) = stand_alone(&dir, text) else {
            continue;
        };
        fs::write(dir.join("main.typ"), &text).unwrap();
        let mut compiler = Compiler::open(&Location::find(&dir).unwrap()).unwrap();
        let latex = match compiler.export(&ExportFormat::Latex) {
            Ok(files) => files.into_iter().next().unwrap(),
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        let mut tex = String::new();
        zip::ZipArchive::new(std::io::Cursor::new(&latex))
            .unwrap()
            .by_name("main.tex")
            .unwrap()
            .read_to_string(&mut tex)
            .unwrap();
        assert_eq!(unbalanced(&tex), 0, "{name}: braces do not balance");
        let files = match compiler.export(&ExportFormat::Docx) {
            Ok(files) => files,
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        if let Some(out) = std::env::var_os("QUOIN_EXPORT_DIR") {
            let out = std::path::Path::new(&out).join("word");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".docx")), &files[0]).unwrap();
            let out = out.with_file_name("latex");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".zip")), &latex).unwrap();
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&files[0])).unwrap();
        for i in 0..zip.len() {
            let mut part = zip.by_index(i).unwrap();
            let part_name = part.name().unwrap().into_owned();
            if !part_name.ends_with(".xml") && !part_name.ends_with(".rels") {
                continue;
            }
            let mut xml = String::new();
            part.read_to_string(&mut xml).unwrap();
            if let Err(e) = roxmltree::Document::parse(&xml) {
                panic!("{name} {part_name}: {e}");
            }
        }
        let mut body = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut body)
            .unwrap();
        // Some stand-ins leave nothing to read (their text came from a package).
        if body.contains("<w:t") {
            written += 1;
        }
    }
    let _ = fs::remove_dir_all(&work);
    assert!(written >= 12, "only {written} documents with text");
}

/// Opening braces less closing ones, leaving out escaped braces and
/// verbatim blocks.
fn unbalanced(tex: &str) -> i64 {
    let mut depth = 0;
    let mut verbatim = false;
    for line in tex.lines() {
        if line.starts_with("\\begin{verbatim}") {
            verbatim = true;
            continue;
        }
        if line.starts_with("\\end{verbatim}") {
            verbatim = false;
            continue;
        }
        if verbatim {
            continue;
        }
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '%' => break,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
    }
    depth
}
