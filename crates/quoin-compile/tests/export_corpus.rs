//! Writes the corpus and the templates Quoin ships as PDF/A-2b and PDF/UA-1 for veraPDF to check (#23).
//! Run in CI with `QUOIN_EXPORT_DIR=<folder> cargo test --test export_corpus
//! -- --ignored`, then validate the folder with veraPDF.
//!
//! Typst refuses to write a PDF that it knows breaks a standard; those
//! refusals are listed in `refused.txt`, and every PDF it does write must
//! pass veraPDF.

use std::fs;
use std::path::PathBuf;

use quoin_compile::{Compiler, ExportFormat, Location, PdfKind};

mod common;
use common::{corpus, stand_alone, templates};

#[test]
#[ignore = "writes PDFs for veraPDF; CI runs it"]
fn the_corpus_exports_to_archive_and_accessible_pdf() {
    let out = PathBuf::from(std::env::var_os("QUOIN_EXPORT_DIR").expect("set QUOIN_EXPORT_DIR"));
    let work = out.join("work");
    let mut written = 0;
    let mut refused = Vec::new();
    for (name, text) in &corpus() {
        let stem = name.trim_end_matches(".typ");
        let dir = work.join(stem);
        fs::create_dir_all(&dir).unwrap();
        let Some(text) = stand_alone(&dir, text) else {
            eprintln!("    left out: {name} needs files the corpus does not keep");
            continue;
        };
        // PDF/UA-1 needs a title. Corpus files are parts of larger works,
        // so each stands in with its file name where it sets none.
        let text = if text.contains("set document(") {
            text
        } else {
            format!("#set document(title: \"{stem}\")\n{text}")
        };
        fs::write(dir.join("main.typ"), &text).unwrap();
        let mut compiler = Compiler::open(&Location::find(&dir).unwrap()).unwrap();
        for (kind, folder) in [(PdfKind::A2b, "a-2b"), (PdfKind::Ua1, "ua-1")] {
            match compiler.export(&ExportFormat::Pdf {
                standard: Some(kind),
            }) {
                Ok(files) => {
                    let target = out.join(folder);
                    fs::create_dir_all(&target).unwrap();
                    fs::write(target.join(format!("{stem}.pdf")), &files[0]).unwrap();
                    written += 1;
                }
                Err(d) => {
                    let first = d.first().map_or(String::new(), |d| d.message.clone());
                    eprintln!("    Typst refused {folder} for {name}: {first}");
                    refused.push(format!("{folder} {name}: {first}"));
                }
            }
        }
    }
    // The templates Quoin ships must meet both, with no refusals.
    for (name, dir, _) in templates(&work) {
        let mut compiler = Compiler::open(&Location::find(&dir).unwrap()).unwrap();
        for (kind, folder) in [(PdfKind::A2b, "a-2b"), (PdfKind::Ua1, "ua-1")] {
            let format = ExportFormat::Pdf {
                standard: Some(kind),
            };
            let files = compiler
                .export(&format)
                .unwrap_or_else(|why| panic!("{name} refused {folder}: {why:?}"));
            fs::write(
                out.join(folder).join(format!("template-{name}.pdf")),
                &files[0],
            )
            .unwrap();
            written += 1;
        }
    }
    eprintln!("    wrote {written} PDFs; Typst refused {}", refused.len());
    fs::write(out.join("refused.txt"), refused.join("\n")).unwrap();
    // Every stood-alone document must make an archive PDF. Accessibility
    // asks more of the source (alt text for pictures and maths, headings
    // that start at level 1), so a refusal there is reported, not failed.
    let archive: Vec<_> = refused.iter().filter(|r| r.starts_with("a-2b")).collect();
    assert!(archive.is_empty(), "PDF/A-2b refused: {archive:?}");
    assert!(written >= 16, "only {written} PDFs written");
}
