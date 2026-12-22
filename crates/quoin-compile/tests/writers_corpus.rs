//! Every corpus document makes a Word file whose parts are well-formed
//! XML (#24), LaTeX whose braces balance (#25), slides and a book
//! whose links all lead somewhere, and a web page a screen reader can find
//! its way about. Office, TeX and reading apps refuse a file over one
//! stray character, so this checks the writers against real documents
//! rather than tidy examples. CI runs it with
//! `cargo test --test writers_corpus -- --ignored`, and gives the books
//! to EPUBCheck.

use std::collections::HashSet;
use std::fs;
use std::io::Read;

use quoin_compile::{Compiler, ExportFormat, Location};

mod common;
use common::{corpus, stand_alone};

#[test]
#[ignore = "compiles the whole corpus; CI runs it in the export job"]
fn the_corpus_exports_to_well_formed_word_slides_latex_web_pages_and_books() {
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
        let book = match compiler.export(&ExportFormat::Epub) {
            Ok(files) => files.into_iter().next().unwrap(),
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        let slides = match compiler.export(&ExportFormat::Pptx) {
            Ok(files) => files.into_iter().next().unwrap(),
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        let files = match compiler.export(&ExportFormat::Docx) {
            Ok(files) => files,
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        let web = match compiler.export(&ExportFormat::Html) {
            Ok(files) => String::from_utf8(files.into_iter().next().unwrap()).unwrap(),
            Err(d) => panic!("{name}: {:?}", d.first().map(|d| &d.message)),
        };
        assert_eq!(web.matches("<main").count(), 1, "{name}: one main part");
        assert!(web.contains("<title>"), "{name}: a title");
        assert!(
            web.contains("<h1") || !(2..7).any(|n| web.contains(&format!("<h{n}"))),
            "{name}: headings start at the first level"
        );
        if let Some(out) = std::env::var_os("QUOIN_EXPORT_DIR") {
            let out = std::path::Path::new(&out).join("word");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".docx")), &files[0]).unwrap();
            let out = out.with_file_name("latex");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".zip")), &latex).unwrap();
            let out = out.with_file_name("epub");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".epub")), &book).unwrap();
            let out = out.with_file_name("slides");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".pptx")), &slides).unwrap();
            let out = out.with_file_name("web");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(name.replace(".typ", ".html")), &web).unwrap();
        }
        check_book(name, &book);
        check_slides(name, &slides);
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

/// Every file is XML, no id is used twice in one, and every link and
/// picture leads to something in the book.
fn check_book(name: &str, book: &[u8]) {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(book)).unwrap();
    let files: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    let mut texts = Vec::new();
    for file in &files {
        if [".xhtml", ".opf", ".xml"].iter().any(|e| file.ends_with(e)) {
            let mut text = String::new();
            zip.by_name(file)
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            texts.push((file.clone(), text));
        }
    }
    let mut ids = HashSet::new();
    let mut links = Vec::new();
    for (file, text) in &texts {
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let xml = match roxmltree::Document::parse_with_options(text, options) {
            Ok(xml) => xml,
            Err(e) => panic!("{name} {file}: {e}"),
        };
        for node in xml.descendants() {
            if let Some(id) = node.attribute("id") {
                assert!(
                    ids.insert(format!("{file}#{id}")),
                    "{name} {file}: {id} twice"
                );
            }
            for key in ["href", "src"] {
                if let Some(to) = node.attribute(key)
                    && !to.contains(':')
                {
                    links.push(if to.starts_with('#') {
                        format!("{file}{to}")
                    } else {
                        format!("book/{to}")
                    });
                }
            }
        }
    }
    for link in links {
        assert!(
            ids.contains(&link) || files.contains(&link),
            "{name}: {link} leads nowhere"
        );
    }
}

/// Every part is XML, and everything one part points at is in the file.
fn check_slides(name: &str, slides: &[u8]) {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(slides)).unwrap();
    let files: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    for file in files.iter().filter(|f| !f.starts_with("ppt/media/")) {
        let mut text = String::new();
        zip.by_name(file)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        let xml = match roxmltree::Document::parse(&text) {
            Ok(xml) => xml,
            Err(e) => panic!("{name} {file}: {e}"),
        };
        if !file.ends_with(".rels") {
            continue;
        }
        for node in xml
            .descendants()
            .filter(|n| n.tag_name().name() == "Relationship")
        {
            if node.attribute("TargetMode") == Some("External") {
                continue;
            }
            // From `ppt/slides/_rels/slide1.xml.rels`, say, to `ppt/media`.
            let mut at: Vec<&str> = file.split('/').collect();
            at.truncate(at.len() - 2);
            for step in node.attribute("Target").unwrap().split('/') {
                if step == ".." {
                    at.pop();
                } else {
                    at.push(step);
                }
            }
            let to = at.join("/");
            assert!(files.contains(&to), "{name} {file}: no {to}");
        }
    }
    assert!(files.iter().any(|f| f == "ppt/slides/slide1.xml"), "{name}");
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
