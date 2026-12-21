//! Every corpus document makes a Word file whose parts are well-formed
//! XML (#24). Word refuses a file over one stray character, so this checks
//! the writer against real documents rather than tidy examples. CI runs
//! it with `cargo test --test word_corpus -- --ignored`.

use std::fs;
use std::io::Read;

use quoin_compile::{Compiler, ExportFormat, Location};

mod common;
use common::{corpus, stand_alone};

#[test]
#[ignore = "compiles the whole corpus; CI runs it in the export job"]
fn the_corpus_exports_to_well_formed_word_documents() {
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
        let files = match compiler.export(&ExportFormat::Docx) {
            Ok(files) => files,
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        if let Some(out) = std::env::var_os("QUOIN_EXPORT_DIR") {
            let out = std::path::Path::new(&out).join("word");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".docx")), &files[0]).unwrap();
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
