//! Compiling document folders: pages, unsaved text, errors and speed.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Compiler, Fix, FontHome, Level, Location};

/// A throwaway document folder, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("quoin-compile-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, text) in files {
            let file = dir.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(folder: &Folder) -> Compiler {
    Compiler::open(&Location::find(folder.path()).unwrap()).unwrap()
}

#[test]
fn a_folder_compiles_to_one_svg_per_page() {
    let folder = Folder::new(
        "pages",
        &[
            (
                "main.typ",
                "#set page(width: 10cm, height: 10cm)\n= Hello\n#include \"chapter.typ\"\n#pagebreak()\nTwo",
            ),
            ("chapter.typ", "From the chapter."),
        ],
    );
    let compiled = open(&folder).compile(&HashSet::new());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );
    let pages = compiled.pages.unwrap();
    assert_eq!(pages.len(), 2);
    let first = pages[0].svg.as_deref().unwrap();
    assert!(first.starts_with("<svg"));
    assert!((pages[0].width - 283.46).abs() < 0.1, "{}", pages[0].width);
}

#[test]
fn pages_the_caller_holds_come_back_without_svg() {
    let folder = Folder::new(
        "known",
        &[("main.typ", "#set page(height: 6cm)\nOne\n#pagebreak()\nTwo")],
    );
    let mut compiler = open(&folder);
    let first = compiler.compile(&HashSet::new()).pages.unwrap();
    let known: HashSet<String> = first.iter().map(|p| p.hash.clone()).collect();

    compiler
        .set_source(
            "main.typ",
            "#set page(height: 6cm)\nOne\n#pagebreak()\nTwo, changed",
        )
        .unwrap();
    let second = compiler.compile(&known).pages.unwrap();
    assert_eq!(second[0].hash, first[0].hash);
    assert!(second[0].svg.is_none(), "unchanged page was sent again");
    assert_ne!(second[1].hash, first[1].hash);
    assert!(second[1].svg.is_some(), "changed page was not sent");
}

#[test]
fn a_document_can_be_written_in_while_its_pages_are_set() {
    // Issue #314.
    let folder = Folder::new("behind", &[("main.typ", "One")]);
    let mut compiler = open(&folder);
    let known = HashSet::new();
    let started = compiler.start();
    compiler.set_source("main.typ", "One and two").unwrap();
    let (old, current) = compiler.keep(started.finish(&known));
    assert!(!current);
    let started = compiler.start();
    // The same text again changes nothing.
    compiler.set_source("main.typ", "One and two").unwrap();
    let (new, current) = compiler.keep(started.finish(&known));
    assert!(current);
    assert_ne!(old.pages.unwrap()[0].hash, new.pages.unwrap()[0].hash);
    let started = compiler.start();
    compiler.refresh();
    assert!(!compiler.keep(started.finish(&known)).1);
}

#[test]
fn unsaved_text_wins_until_it_is_forgotten() {
    let folder = Folder::new("overlay", &[("main.typ", "Saved")]);
    let mut compiler = open(&folder);
    let saved = compiler.compile(&HashSet::new()).pages.unwrap()[0]
        .hash
        .clone();
    compiler.set_source("main.typ", "Not yet saved").unwrap();
    let edited = compiler.compile(&HashSet::new()).pages.unwrap()[0]
        .hash
        .clone();
    assert_ne!(saved, edited);
    compiler.forget_source("main.typ");
    let back = compiler.compile(&HashSet::new()).pages.unwrap()[0]
        .hash
        .clone();
    assert_eq!(saved, back);
}

#[test]
fn saving_keeps_text_typed_while_the_file_was_written() {
    let folder = Folder::new("saved-newer", &[("main.typ", "Old")]);
    let mut compiler = open(&folder);
    compiler
        .set_source("main.typ", "Older, then newer")
        .unwrap();
    fs::write(folder.path().join("main.typ"), "Older").unwrap();
    compiler.saved_source("main.typ", "Older");
    assert_eq!(
        compiler.all_unsaved(),
        [("main.typ".to_string(), "Older, then newer".to_string())]
    );
    fs::write(folder.path().join("main.typ"), "Older, then newer").unwrap();
    compiler.saved_source("main.typ", "Older, then newer");
    assert!(compiler.all_unsaved().is_empty());
}

#[test]
fn errors_name_the_file_and_the_bytes() {
    let folder = Folder::new(
        "errors",
        &[
            ("main.typ", "#include \"chapter.typ\""),
            ("chapter.typ", "Fine #nope"),
        ],
    );
    let compiled = open(&folder).compile(&HashSet::new());
    assert!(compiled.pages.is_none());
    let error = &compiled.diagnostics[0];
    assert_eq!(error.severity, Level::Error);
    assert_eq!(error.file.as_deref(), Some("chapter.typ"));
    assert_eq!(error.range, Some((6, 10)));
    assert!(error.message.contains("nope"), "{}", error.message);
}

#[test]
fn a_missing_package_is_an_error_not_a_download() {
    let folder = Folder::new(
        "package",
        &[(
            "main.typ",
            "#import \"@preview/surely-not-installed-quoin:9.9.9\": *",
        )],
    );
    let compiled = open(&folder).compile(&HashSet::new());
    assert!(compiled.pages.is_none());
    assert!(
        compiled.diagnostics[0]
            .message
            .contains("package not found"),
        "{}",
        compiled.diagnostics[0].message
    );
    // It says which, for the interface to offer it (#190).
    assert_eq!(
        compiled.diagnostics[0].package.as_deref(),
        Some("@preview/surely-not-installed-quoin:9.9.9")
    );
}

#[test]
fn only_packages_of_typst_universe_can_be_fetched() {
    let folder = Folder::new(
        "own-package",
        &[("main.typ", "#import \"@local/surely-not-here:1.0.0\": *")],
    );
    let compiled = open(&folder).compile(&HashSet::new());
    let error = &compiled.diagnostics[0];
    assert!(error.message.contains("package not found"));
    assert_eq!(error.package, None);
}

#[test]
fn a_chapter_opens_its_whole_document() {
    let folder = Folder::new(
        "find",
        &[
            ("quoin.toml", ""),
            ("main.typ", "#include \"chapters/one.typ\""),
            ("chapters/one.typ", "One"),
        ],
    );
    let found = Location::find(&folder.path().join("chapters/one.typ")).unwrap();
    assert_eq!(found.root, folder.path());
    assert_eq!(found.main, "main.typ");

    let loose = Folder::new("loose", &[("notes.typ", "Notes")]);
    let found = Location::find(&loose.path().join("notes.typ")).unwrap();
    assert_eq!(found.root, loose.path());
    assert_eq!(found.main, "notes.typ");
    // A folder opened from the file manager (#89) with one Typst file and
    // no main.typ starts from that file.
    let found = Location::find(loose.path()).unwrap();
    assert_eq!(found.main, "notes.typ");

    let several = Folder::new("several", &[("a.typ", "A"), ("b.typ", "B")]);
    let why = Location::find(several.path()).unwrap_err().to_string();
    assert!(why.contains("several Typst files"), "{why}");
    let empty = Folder::new("no-typst", &[("notes.txt", "Hi")]);
    let why = Location::find(empty.path()).unwrap_err().to_string();
    assert!(why.contains("has no Typst files"), "{why}");
    // quoin.toml naming a missing file is still a plain error.
    let named = Folder::new(
        "named",
        &[("quoin.toml", "main = \"book.typ\"\n"), ("a.typ", "A")],
    );
    let why = Location::find(named.path()).unwrap_err().to_string();
    assert!(why.contains("book.typ"), "{why}");
}

#[test]
fn pdf_export_works() {
    let folder = Folder::new("pdf", &[("main.typ", "= Title\nText")]);
    let pdf = open(&folder).pdf().unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}

/// Issue #10: a 30-page document recompiles in under 200 ms after the first
/// compile. Debug builds are several times slower than the app, so the
/// budget is only checked in release (`cargo test --release`).
#[test]
fn thirty_pages_recompile_within_budget() {
    let mut text = String::from("#set page(paper: \"a4\")\n#set par(justify: true)\n");
    for chapter in 1..=30 {
        text.push_str(&format!("= Chapter {chapter}\n"));
        for _ in 0..6 {
            text.push_str(&"Typst lays out this paragraph again only when it changes. ".repeat(8));
            text.push_str("\n\n");
        }
        text.push_str("#pagebreak()\n");
    }
    let folder = Folder::new("speed", &[("main.typ", &text)]);
    let mut compiler = open(&folder);
    let first = compiler.compile(&HashSet::new());
    let pages = first.pages.unwrap();
    assert!(pages.len() >= 30, "{} pages", pages.len());
    let known: HashSet<String> = pages.iter().map(|p| p.hash.clone()).collect();

    let edited = text.replacen("Chapter 15", "Chapter fifteen", 1);
    compiler.set_source("main.typ", &edited).unwrap();
    let again = compiler.compile(&known);
    let sent = again
        .pages
        .unwrap()
        .iter()
        .filter(|p| p.svg.is_some())
        .count();
    assert!(sent <= 2, "{sent} pages redrawn for a one-word edit");
    eprintln!(
        "first {:.0} ms, after an edit {:.0} ms",
        first.millis, again.millis
    );
    if !cfg!(debug_assertions) {
        assert!(again.millis < 200.0, "{:.0} ms", again.millis);
    }
}

/// Issue #13: a click on a page finds the text that drew it, and the text
/// under the cursor is found on the page.
#[test]
fn page_and_source_point_at_each_other() {
    let folder = Folder::new(
        "jump",
        &[
            (
                "main.typ",
                "#set page(width: 10cm, height: 10cm, margin: 1cm)\n#include \"chapter.typ\"",
            ),
            ("chapter.typ", "Hello from the chapter."),
        ],
    );
    let mut compiler = open(&folder);
    assert!(
        compiler.jump_from_click(0, 30.0, 30.0).is_none(),
        "nothing compiled yet"
    );
    compiler.compile(&HashSet::new());

    let offset = "Hello from the ".len();
    let points = compiler.jump_from_cursor("chapter.typ", offset);
    assert_eq!(points.len(), 1, "{points:?}");
    let at = points[0];
    assert_eq!(at.page, 0);
    // One centimetre margin is 28.35 pt.
    assert!(at.x > 28.0 && at.y > 28.0, "{at:?}");

    // A click a little to the right of the start of the line lands in the text.
    match compiler.jump_from_click(0, 40.0, at.y - 2.0) {
        Some(quoin_compile::Target::Source { file, offset }) => {
            assert_eq!(file, "chapter.typ");
            assert!(offset < "Hello from the chapter.".len(), "{offset}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        compiler.jump_from_click(0, 5.0, 5.0).is_none(),
        "the margin is empty"
    );
    assert!(
        compiler.jump_from_click(3, 40.0, 40.0).is_none(),
        "there is no page 4"
    );
}

#[test]
fn a_page_starts_where_its_writing_does() {
    let long = "Boats and tides. ".repeat(400);
    let main = format!(
        "#set page(width: 10cm, height: 10cm, margin: 1cm, header: [Harbour news])\n#outline()\n#pagebreak()\n= Tides <t>\n\nSea.\n\n#pagebreak()\n\n{long}\n"
    );
    let folder = Folder::new("starts", &[("main.typ", &main)]);
    let mut compiler = open(&folder);
    compiler.compile(&HashSet::new());
    let start = |page: usize| compiler.page_start(page).map(|(_, at)| at);
    let heading = main.find("Tides <t>");
    // The first page has only the contents, whose words are those of a heading.
    assert_eq!([0, 1].map(start), [heading, heading]);
    assert_eq!(start(2), main.find("Boats"));
    let next = start(3).unwrap();
    assert!(next > main.find("Boats").unwrap() + 100);
    assert_eq!(compiler.jump_from_cursor("main.typ", next)[0].page, 3);
    assert_eq!(start(99), None);
}

#[test]
fn the_cursor_is_found_to_the_letter() {
    let main = concat!(
        "#set page(width: 6cm, height: 6cm, margin: 1cm)\n",
        "#set text(12pt)\n",
        "#outline()\n",
        "= One\n",
        "Wide  words\\# go on over more than one line of it. \n",
    );
    let folder = Folder::new("letter", &[("main.typ", main)]);
    let mut compiler = open(&folder);
    compiler.compile(&HashSet::new());
    let points = |at: usize| compiler.jump_from_cursor("main.typ", at);
    let one = |piece: &str| {
        let found = points(main.find(piece).unwrap());
        assert_eq!(found.len(), 1, "{piece}: {found:?}");
        found[0]
    };
    // Letter by letter along a line, over spaces and escapes.
    let line: Vec<_> = ["Wide", "ide", "words", "ords", "\\#", " go on", "go on"]
        .map(one)
        .into();
    assert!(line.is_sorted_by(|a, b| a.x < b.x), "{line:?}");
    assert!(line.iter().all(|p| p.y == line[0].y), "{line:?}");
    // On to the next lines, and after the last letter.
    let late = one("it. ");
    assert!(late.y > line[0].y, "{late:?}");
    let end = points(main.len() - 2)[0];
    assert!(end.y == late.y && end.x > late.x, "{end:?}");
    assert_eq!(points(main.len() - 1), [end], "a space not drawn yet");
    // A heading is in the list of contents too.
    assert_eq!(points(main.find("ne\n").unwrap()).len(), 2);
}

/// Issue #379: in Hebrew the cursor goes from the right to the left.
#[test]
fn the_cursor_is_found_in_words_that_run_from_the_right() {
    let main =
        "#set text(lang: \"he\")\n\u{5de}\u{5d1}\u{5d5}\u{5d0} \u{5e9}\u{5dc}\u{5d5}\u{5dd} abc\n";
    let folder = Folder::new("right", &[("main.typ", main)]);
    let mut compiler = open(&folder);
    compiler.compile(&HashSet::new());
    let x = |piece: char| compiler.jump_from_cursor("main.typ", main.find(piece).unwrap())[0].x;
    let line = ['\u{5de}', '\u{5d1}', '\u{5d0}', '\u{5e9}', '\u{5dd}'].map(x);
    assert!(line.is_sorted_by(|a, b| a > b), "{line:?}");
    assert!(x('b') < x('c') && x('c') < x('\u{5dd}'));
}

/// Issue #213: a list of contents and a running header repeat a heading, and
/// the pages must go to the heading itself.
#[test]
fn a_heading_is_found_where_it_is_written_first() {
    let main = concat!(
        "#set page(width: 10cm, height: 10cm, margin: 2cm, header: context {\n",
        "  let before = query(heading).filter(h => h.location().page() <= here().page())\n",
        "  if before.len() > 0 { before.last().body }\n",
        "})\n",
        "#outline()\n",
        "#pagebreak()\n",
        "= First\n",
        "== Inner\n",
        "Words of the first.\n",
        "#pagebreak()\n",
        "More.\n",
        "#pagebreak()\n",
        "= Second\n",
        "Words of the second.\n",
    );
    let folder = Folder::new("heading-first", &[("main.typ", main)]);
    let mut compiler = open(&folder);
    compiler.compile(&HashSet::new());
    let points = |piece: &str| compiler.jump_from_cursor("main.typ", main.find(piece).unwrap());
    for (heading, words, page) in [
        ("First", "Words of the first", 1),
        ("Inner", "Words of the first", 1),
        ("Second", "Words of the second", 3),
    ] {
        let found = points(heading);
        assert!(found.len() > 1, "{heading}: {found:?}");
        let next = points(words)[0];
        assert_eq!(
            (found[0].page, next.page),
            (page, page),
            "{heading}: {found:?}"
        );
        // Not the header, which is above two centimetres.
        assert!(
            found[0].y > 57.0 && found[0].y < next.y,
            "{heading}: {found:?}"
        );
    }
}

/// Issue #13: a click on a figure's picture, its caption or a table cell
/// leads to the source that drew it.
#[test]
fn clicks_on_figures_and_tables_lead_to_their_source() {
    let main = concat!(
        "#set page(width: 10cm, height: 10cm, margin: 1cm)\n",
        "#figure(image(\"dot.svg\", width: 2cm), caption: [A small dot])\n\n",
        "#table(columns: 2, [alpha], [beta])\n",
    );
    let folder = Folder::new(
        "figures",
        &[
            ("main.typ", main),
            (
                "dot.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"5\"/></svg>",
            ),
        ],
    );
    let mut compiler = open(&folder);
    let compiled = compiler.compile(&HashSet::new());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );

    let source_at = |x: f64, y: f64| match compiler.jump_from_click(0, x, y) {
        Some(quoin_compile::Target::Source { file, offset }) => {
            assert_eq!(file, "main.typ");
            offset
        }
        other => panic!("a click at ({x}, {y}) led to {other:?}"),
    };
    let within = |offset: usize, piece: &str| {
        let start = main.find(piece).unwrap();
        assert!(
            (start..=start + piece.len()).contains(&offset),
            "{offset} is not in {piece:?} at {start}"
        );
    };

    // Each piece is found by asking where its text is drawn, then clicked
    // a little inside that point.
    for piece in ["A small dot", "alpha", "beta"] {
        let offset = main.find(piece).unwrap() + 2;
        let points = compiler.jump_from_cursor("main.typ", offset);
        assert_eq!(points.len(), 1, "{piece}: {points:?}");
        let at = points[0];
        within(source_at(at.x + 2.0, at.y - 2.0), piece);
    }

    // The picture is 2 cm wide, centred under the 1 cm top margin.
    let centre = 5.0 * 28.3465;
    within(
        source_at(centre, 28.3465 + 20.0),
        "image(\"dot.svg\", width: 2cm)",
    );
}

/// Issue #14: `quoin.toml` names the main file and the font folders.
#[test]
fn fonts_say_where_they_come_from() {
    let folder = Folder::new("fonts", &[("main.typ", "Hi"), ("fonts/note.txt", "x")]);
    let sans = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/SourceSans3-Regular.ttf");
    std::fs::copy(sans, folder.path().join("fonts/a.ttf")).unwrap();
    let all = open(&folder).font_families();
    let from = |name: &str| all.iter().find(|f| f.name == name).map(|f| f.from);
    assert_eq!(from("Source Serif 4"), Some(FontHome::Quoin));
    // One that comes with Quoin is everywhere, whoever else has it.
    assert_eq!(from("Source Sans 3"), Some(FontHome::Quoin));
    assert!(all.iter().all(|f| !f.name.ends_with(" Math")));
    assert!(all.is_sorted_by_key(|f| f.name.to_lowercase()));
}

#[test]
fn a_font_put_in_the_document_is_found_without_opening_it_again() {
    let folder = Folder::new("fonts-later", &[("main.typ", "Hi")]);
    let mut compiler = open(&folder);
    let from = |c: &Compiler| {
        let all = c.font_families();
        all.iter()
            .find(|f| f.name == "Sample Face 3")
            .map(|f| f.from)
    };
    assert_eq!(from(&compiler), None);

    // One of ours under a name no computer has.
    let sans = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/SourceSans3-Regular.ttf");
    let mut font = std::fs::read(sans).unwrap();
    let wide = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<u8>>()
    };
    for (old, new) in [
        (wide("Source Sans 3"), wide("Sample Face 3")),
        (b"Source Sans 3".to_vec(), b"Sample Face 3".to_vec()),
    ] {
        for at in 0..font.len() - old.len() {
            if font[at..].starts_with(&old) {
                font[at..at + new.len()].copy_from_slice(&new);
            }
        }
    }
    std::fs::create_dir_all(folder.path().join("fonts")).unwrap();
    std::fs::write(folder.path().join("fonts/sample.ttf"), font).unwrap();
    compiler.refresh_after(&["main.typ".into()]);
    assert_eq!(from(&compiler), None, "looked for fonts when none changed");
    compiler.refresh_after(&["fonts/sample.ttf".into()]);
    assert_eq!(from(&compiler), Some(FontHome::Document));
    std::fs::remove_file(folder.path().join("fonts/sample.ttf")).unwrap();
    compiler.refresh_after(&["fonts/sample.ttf".into()]);
    assert_eq!(from(&compiler), None);
}

#[test]
fn settings_name_the_main_file() {
    let folder = Folder::new(
        "settings",
        &[
            (
                "quoin.toml",
                "main = \"thesis.typ\"\nfonts = [\"type\"]\n\n[editor]\nfunctions = [\"note\"]\n",
            ),
            ("thesis.typ", "= Thesis\n#include \"chapters/one.typ\""),
            ("chapters/one.typ", "Chapter one."),
        ],
    );
    let whole = Location::find(folder.path()).unwrap();
    assert_eq!(whole.main, "thesis.typ");
    // Opening a chapter opens the whole document at its main file.
    let from_chapter = Location::find(&folder.path().join("chapters/one.typ")).unwrap();
    assert_eq!(from_chapter, whole);
    let mut compiler = Compiler::open(&whole).unwrap();
    assert_eq!(compiler.compile(&HashSet::new()).pages.unwrap().len(), 1);
}

#[test]
fn bad_settings_are_named_and_the_document_still_opens() {
    for (text, says) in [
        ("main = ", "is damaged"),
        (
            "main = \"../elsewhere.typ\"",
            "inside the document's folder",
        ),
        (
            "fonts = [\"/usr/share/fonts\"]",
            "inside the document's folder",
        ),
        ("main = 3", "is damaged"),
        ("main = \"gone.typ\"", "starts from gone.typ"),
    ] {
        let files = [("quoin.toml", text), ("main.typ", "Hi"), ("b.typ", "B")];
        let folder = Folder::new("bad-settings", &files);
        let found = Location::find(folder.path()).unwrap();
        assert_eq!(found.main, "main.typ", "{text:?}");
        let why = found.trouble().unwrap();
        assert!(why.contains(says), "{text:?} gave {why}");
        assert!(Compiler::open(&found).is_ok(), "{text:?}");
        // By its file, too.
        let by_file = Location::find(&folder.path().join("main.typ")).unwrap();
        assert_eq!(by_file.main, "main.typ", "{text:?}");

        // Nothing else says where the document starts.
        std::fs::remove_file(folder.path().join("main.typ")).unwrap();
        std::fs::write(folder.path().join("c.typ"), "C").unwrap();
        let why = Location::find(folder.path()).unwrap_err().to_string();
        assert!(
            why.contains("quoin.toml") || why.contains("gone.typ"),
            "{text:?} gave {why}"
        );
    }
    let good = Folder::new(
        "good-settings",
        &[("quoin.toml", "main = \"a.typ\""), ("a.typ", "")],
    );
    assert_eq!(Location::find(good.path()).unwrap().trouble(), None);
}

#[test]
fn references_and_footnotes_renumber_when_the_text_changes() {
    let before =
        "#set heading(numbering: \"1.\")\n= One\n= Two <two>\nSee @two.#footnote[First.]\n";
    let folder = Folder::new("refs", &[("main.typ", before)]);
    let mut compiler = open(&folder);
    let compiled = compiler.compile(&HashSet::new());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );
    let text = compiler.page_text(0).unwrap().replace('\u{a0}', " ");
    assert!(text.contains("Section 2"), "{text}");

    let after = before
        .replace("= One\n", "= One\n= Inserted\n")
        .replace("See @two.", "Earlier.#footnote[New.] See @two.");
    compiler.set_source("main.typ", &after).unwrap();
    let compiled = compiler.compile(&HashSet::new());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );
    let text = compiler.page_text(0).unwrap().replace('\u{a0}', " ");
    assert!(text.contains("Section 3"), "{text}");
    assert!(!text.contains("Section 2"), "{text}");
    // The footnote that was first is now second.
    let first = text.find("New.").unwrap();
    let second = text.find("First.").unwrap();
    assert!(first < second, "{text}");
    assert!(text[..second].trim_end().ends_with('2'), "{text}");
}

mod export {
    use super::*;
    use quoin_compile::{ExportFormat, PdfKind, Remark, Said};

    const TEXT: &str = "#set document(title: [Notes])\n#set page(width: 4in, height: 3in)\n#set text(lang: \"en\")\n= Notes\nOne\n#pagebreak()\nTwo";

    #[test]
    fn a_web_page_is_one_file_with_the_text_and_headings() {
        let text = "#set document(title: [Notes])\n= Notes\nOne *bold* idea.\n\n- first\n- second\n\n#image(\"dot.svg\", alt: \"A dot\")\n";
        let dot = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
        let folder = Folder::new("export-html", &[("main.typ", text), ("dot.svg", dot)]);
        let mut compiler = open(&folder);
        let pages = compiler.export(&quoin_compile::ExportFormat::Html).unwrap();
        assert_eq!(pages.len(), 1);
        let html = std::str::from_utf8(&pages[0]).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
        assert!(html.contains("<title>Notes</title>"), "{html}");
        assert!(html.contains("<h1>Notes</h1>"), "{html}");
        assert!(html.contains("<strong>bold</strong>"), "{html}");
        assert!(html.contains("<li>second</li>"), "{html}");
        assert!(html.contains("alt=\"A dot\""), "{html}");
        // The picture is in the page, so the file stands alone.
        assert!(html.contains("src=\"data:image/svg+xml;base64,"), "{html}");
    }

    #[test]
    fn a_web_page_has_a_main_part_a_first_heading_and_marked_notes() {
        let page = |name: &str, text: &str| {
            let folder = Folder::new(name, &[("main.typ", text)]);
            let file = open(&folder).export(&ExportFormat::Html).unwrap().remove(0);
            String::from_utf8(file).unwrap()
        };
        let html = page(
            "web-plain",
            "= One\nText#footnote[A note.]\n== Two\n====== Six\n======= Seven\n= Three",
        );
        assert_eq!(html.matches("<main").count(), 1, "{html}");
        assert!(html.contains("<h1>One</h1>"), "{html}");
        assert!(html.contains("<h2>Two</h2>"), "{html}");
        assert!(html.contains("<h1>Three</h1>"), "{html}");
        assert!(html.contains("aria-level=\"6\""), "{html}");
        assert!(html.contains("aria-level=\"7\""), "{html}");
        assert!(!html.contains("aria-level=\"8\""), "{html}");
        for role in ["doc-noteref", "doc-backlink"] {
            let mark = html.find(&format!("role=\"{role}\"")).unwrap();
            let before = &html[..mark];
            assert!(before.rfind("<a ") > before.rfind("<sup"), "{html}");
        }
        // With no title in the settings, the first heading names the page.
        assert!(html.contains("<title>One</title>"), "{html}");
        let html = page("web-noted", "= One#footnote[A note.]");
        assert!(html.contains("<title>One</title>"), "{html}");
        let html = page("web-wordless", "Only words.");
        assert!(html.contains("<title>Untitled</title>"), "{html}");
        let html = page("web-styled", "#show link: underline\nA#footnote[B]");
        assert!(html.contains("<sup id"), "{html}");
        assert!(!html.contains("<sup id=\"loc-1\" role"), "{html}");
        // A printed title is the first heading already.
        let html = page("web-title", "#set document(title: [T])\n#title()\n= One");
        assert!(html.contains("<h1>T</h1>"), "{html}");
        assert!(html.contains("<h2>One</h2>"), "{html}");
        let html = page("web-lower", "=== Three\n== Two");
        assert!(html.contains("<h2>Three</h2>"), "{html}");
        assert!(html.contains("<h1>Two</h1>"), "{html}");
        // A main part of the writer's own is left as it is.
        let html = page("web-main", "#html.elem(\"main\")[Own words]");
        assert_eq!(html.matches("<main").count(), 1, "{html}");
    }

    /// One part of a .docx, as text.
    fn docx_part(file: &[u8], name: &str) -> String {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
        let mut part = zip.by_name(name).unwrap();
        let mut text = String::new();
        part.read_to_string(&mut text).unwrap();
        text
    }

    #[test]
    fn a_word_document_keeps_headings_lists_tables_links_and_pictures() {
        use base64::Engine as _;
        let text = "#set document(title: [Notes])\n= Notes\nOne *bold* and _slanted_ idea, see #link(\"https://example.org\")[the site].\n\n== Plan\n- first\n- second\n\n+ one\n+ two\n\n#table(columns: 2, table.header[Name][Count], [Ash], [3])\n\n#figure(image(\"dot.png\", alt: \"A red dot\"), caption: [A dot])\n";
        let folder = Folder::new("export-docx", &[("main.typ", text)]);
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==")
            .unwrap();
        fs::write(folder.path().join("dot.png"), png).unwrap();
        let mut compiler = open(&folder);
        let files = compiler.export(&ExportFormat::Docx).unwrap();
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!(&file[..2], b"PK");

        let doc = docx_part(file, "word/document.xml");
        assert!(doc.contains("<w:pStyle w:val=\"Heading1\"/>"), "{doc}");
        assert!(doc.contains(">Plan</w:t>"), "{doc}");
        assert!(
            doc.contains("<w:b/></w:rPr><w:t xml:space=\"preserve\">bold</w:t>"),
            "{doc}"
        );
        assert!(
            doc.contains("<w:i/></w:rPr><w:t xml:space=\"preserve\">slanted</w:t>"),
            "{doc}"
        );
        assert!(doc.contains("<w:hyperlink r:id="), "{doc}");
        assert_eq!(doc.matches("<w:numPr>").count(), 4, "{doc}");
        assert!(
            doc.contains("<w:tbl>") && doc.contains("<w:tblHeader/>"),
            "{doc}"
        );
        assert!(doc.contains(">Ash</w:t>"), "{doc}");
        assert!(doc.contains("descr=\"A red dot\""), "{doc}");
        assert!(doc.contains("<w:pStyle w:val=\"Caption\"/>"), "{doc}");

        let rels = docx_part(file, "word/_rels/document.xml.rels");
        assert!(rels.contains("https://example.org"), "{rels}");
        assert!(rels.contains("media/picture1.png"), "{rels}");
        let numbering = docx_part(file, "word/numbering.xml");
        assert_eq!(numbering.matches("<w:num ").count(), 2, "{numbering}");
        assert!(docx_part(file, "docProps/core.xml").contains("<dc:title>Notes</dc:title>"));
        assert!(docx_part(file, "[Content_Types].xml").contains("Extension=\"png\""));
    }

    #[test]
    fn a_word_document_has_the_header_footer_and_page_numbers() {
        let word = |name: &str, text: &str| {
            let folder = Folder::new(name, &[("main.typ", text)]);
            let mut compiler = open(&folder);
            compiler.compile(&HashSet::new());
            compiler.export(&ExportFormat::Docx).unwrap().remove(0)
        };
        let page = "PAGE \\* Arabic";
        // Words with the number on their right, as the form writes them.
        let file = word(
            "docx-running",
            "#set page(numbering: \"1 of 1\", header: [Salt & sand], footer: [Draft #h(1fr) #context counter(page).display(both: true)])\nHello.\n",
        );
        let footer = docx_part(&file, "word/footer1.xml");
        assert!(
            footer.contains(">Draft</w:t></w:r><w:r><w:tab/></w:r><w:fldSimple"),
            "{footer}"
        );
        assert!(
            footer.contains(page) && footer.contains("> of </w:t>"),
            "{footer}"
        );
        assert!(footer.contains("NUMPAGES \\* Arabic"), "{footer}");
        let header = docx_part(&file, "word/header1.xml");
        assert!(
            header.contains(">Salt &amp; sand</w:t>") && !header.contains(page),
            "{header}"
        );
        for (part, says) in [
            (
                "word/document.xml",
                "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rheader\"/>",
            ),
            ("word/_rels/document.xml.rels", "Target=\"footer1.xml\""),
            ("[Content_Types].xml", "/word/footer1.xml"),
        ] {
            assert!(docx_part(&file, part).contains(says), "{part}");
        }
        // A number that a template asks for, and none at all.
        let file = word(
            "docx-look",
            "#let look(body) = { set page(numbering: \"i\"); body }\n#show: look\nHello.\n",
        );
        let footer = docx_part(&file, "word/footer1.xml");
        assert!(
            footer.contains("w:val=\"center\"") && footer.contains("w:instr=\" PAGE \""),
            "{footer}"
        );
        // The section says how they look, so that the contents agree.
        let document = docx_part(&file, "word/document.xml");
        assert!(document.contains("w:fmt=\"lowerRoman\""), "{document}");
        // The chapters' numbers, where the front has its own.
        let file = word(
            "docx-parts",
            "#set page(numbering: \"i\")\n\nFront.\n\n#set page(numbering: \"1\")\n\nHello.\n",
        );
        assert!(docx_part(&file, "word/footer1.xml").contains(page));
        // A footer written by hand prints no number unless it says so.
        let file = word(
            "docx-by-hand",
            "#set page(numbering: \"1\", footer: [*Mine*])\nHello.\n",
        );
        assert!(!docx_part(&file, "[Content_Types].xml").contains("footer1"));
        let file = word("docx-bare", "Hello.\n");
        assert!(!docx_part(&file, "[Content_Types].xml").contains("footer1"));
    }

    #[test]
    fn a_word_document_can_carry_the_comments() {
        let main = "= Quay\n\nThe *old* quay is \"closed\"#footnote[Since May 1951.] in winter.\n\n- One\n- Two\n\n#include \"two.typ\"\n";
        let two = "Another é file.\n";
        let folder = Folder::new("docx-remarks", &[("main.typ", main), ("two.typ", two)]);
        let on = |file: &str, text: &str, words: &str| Remark {
            file: file.into(),
            at: text.find(words).map(|at| (at, at + words.len())),
            quote: words.into(),
            resolved: false,
            messages: vec![Said {
                author: "Ada B. Lee".into(),
                at: "2026-12-24T10:02:33.123Z".into(),
                text: format!("On <{words}>"),
            }],
        };
        let mut answered = on(
            "main.typ",
            main,
            "old* quay is \"closed\"#footnote[Since May 1951.] in",
        );
        answered.resolved = true;
        answered.messages.push(Said {
            author: "Ben".into(),
            at: String::new(),
            text: "Two\nlines".into(),
        });
        let remarks = [
            on("main.typ", main, "Quay"),
            answered,
            on("main.typ", main, "May"),
            on("two.typ", two, "é fi"),
            on("main.typ", main, "gone"),
        ];
        let file = open(&folder).export_with_remarks(&remarks).unwrap();
        let doc = docx_part(&file, "word/document.xml");
        // The words between the marks of each.
        let words = |id: usize| {
            let start = doc
                .find(&format!("<w:commentRangeStart w:id=\"{id}\"/>"))
                .unwrap();
            let end = doc
                .find(&format!("<w:commentRangeEnd w:id=\"{id}\"/>"))
                .unwrap();
            let mut said = String::new();
            for part in doc[start..end].split("</w:t>") {
                if let Some(at) = part.rfind("<w:t") {
                    said.push_str(&part[at + part[at..].find('>').unwrap() + 1..]);
                }
            }
            said
        };
        assert_eq!(words(0), "Quay");
        assert_eq!(words(1), "old quay is “closed” in");
        assert_eq!(words(2), words(1));
        assert_eq!(words(4), "é fi");
        // One in a footnote is on its number, and one on no words at the top.
        let note = doc.find("<w:footnoteReference").unwrap();
        assert!(
            doc[note..]
                .find("<w:commentReference w:id=\"3\"/>")
                .unwrap()
                < 200,
            "{doc}"
        );
        assert!(doc.find("w:id=\"5\"").unwrap() < doc.find("Quay").unwrap());
        for id in 0..6 {
            assert_eq!(
                doc.matches(&format!("<w:commentReference w:id=\"{id}\"/>"))
                    .count(),
                1
            );
        }
        let comments = docx_part(&file, "word/comments.xml");
        for says in [
            "w:author=\"Ada B. Lee\" w:initials=\"ABL\" w:date=\"2026-12-24T10:02:33Z\"",
            "On &lt;Quay&gt;",
            "On words that are not in this file: “gone”",
        ] {
            assert!(comments.contains(says), "{says}: {comments}");
        }
        let extended = docx_part(&file, "word/commentsExtended.xml");
        assert_eq!(extended.matches("w15:done=\"1\"").count(), 2, "{extended}");
        assert_eq!(
            extended.matches("w15:paraIdParent").count(),
            1,
            "{extended}"
        );
        // Nobody's remarks go out unasked.
        let file = open(&folder).export(&ExportFormat::Docx).unwrap().remove(0);
        assert!(!docx_part(&file, "[Content_Types].xml").contains("comments"));
        assert!(!docx_part(&file, "word/document.xml").contains("comment"));
    }

    #[test]
    fn word_and_latex_take_the_documents_fonts_and_spacing() {
        let text = "#set text(font: \"DejaVu Sans Mono\", size: 12pt)\n#show heading: set text(font: \"Libertinus Serif\")\n#set par(leading: 1.7em, spacing: 2.25em, justify: true)\n\n= One\n\nHello.\n";
        let folder = Folder::new("docx-look-of-text", &[("main.typ", text)]);
        let file = open(&folder).export(&ExportFormat::Docx).unwrap().remove(0);
        let styles = docx_part(&file, "word/styles.xml");
        let usual = styles.lines().find(|l| l.contains("docDefaults")).unwrap();
        for says in [
            "w:ascii=\"DejaVu Sans Mono\"",
            "<w:sz w:val=\"24\"/>",
            "w:line=\"482\"",
            "<w:jc w:val=\"both\"/>",
        ] {
            assert!(usual.contains(says), "{says}: {usual}");
        }
        let heading = styles.lines().find(|l| l.contains("Heading1")).unwrap();
        assert!(
            heading.contains("w:ascii=\"Libertinus Serif\""),
            "{heading}"
        );
        let file = open(&folder)
            .export(&ExportFormat::Latex)
            .unwrap()
            .remove(0);
        let tex = docx_part(&file, "main.tex");
        assert!(tex.contains("\\setmainfont{DejaVu Sans Mono}"), "{tex}");
    }

    #[test]
    fn who_a_quotation_is_from_is_on_the_right() {
        let text = "#quote(block: true, attribution: [Ada])[Read the bar.]\n\nShe said #quote(attribution: [Ada])[so].\n";
        let folder = Folder::new("quotation-from", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let web = String::from_utf8(file(ExportFormat::Html)).unwrap();
        let from = "<div style=\"text-align: right\">— Ada</div>";
        assert_eq!(web.matches(from).count(), 1, "{web}");
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        assert_eq!(word.matches("<w:jc w:val=\"right\"/>").count(), 1, "{word}");
        let tex = docx_part(&file(ExportFormat::Latex), "main.tex");
        assert!(tex.contains("\\begin{flushright}\n— Ada"), "{tex}");
    }

    /// Only the first line of a paragraph that follows another starts
    /// further in (#374).
    #[test]
    fn first_lines_start_further_in_everywhere() {
        let text = "#set par(first-line-indent: 1.5em, spacing: 0.65em)\n\n= One\n\nAlpha.\n\nBeta.\n\n- Item\n\nGamma.\n\nDelta.\n\n#align(center)[Middle.]\n\nMore.\n\n#line(length: 100%)\n\nEpsilon.\n\n#table(columns: 1, [Cell])\n";
        let folder = Folder::new("first-lines", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = file(ExportFormat::Docx);
        let styles = docx_part(&word, "word/styles.xml");
        let style = styles.lines().find(|l| l.contains("\"BodyText\"")).unwrap();
        let settings = "<w:ind w:firstLine=\"330\"/><w:contextualSpacing/>";
        assert!(style.contains(settings), "{style}");
        let body = docx_part(&word, "word/document.xml");
        let of = |words: &str| {
            let at = body.find(&format!(">{words}<")).unwrap();
            let start = body[..at].rfind("<w:p>").unwrap();
            &body[start..at]
        };
        for (words, further) in [
            ("Alpha.", false),
            ("Beta.", true),
            ("Gamma.", false),
            ("Delta.", true),
            ("More.", true),
            ("Epsilon.", false),
        ] {
            let p = of(words);
            assert!(p.contains("\"BodyText\""), "{p}");
            let flush = p.contains("<w:ind w:firstLine=\"0\"/>");
            assert_eq!(!flush, further, "{words}: {p}");
        }
        for words in ["Item", "Middle.", "Cell"] {
            assert!(!of(words).contains("BodyText"), "{words}");
        }
        let tex = docx_part(&file(ExportFormat::Latex), "main.tex");
        assert!(tex.contains("\\setlength{\\parindent}{1.5em}"), "{tex}");
        assert!(!tex.contains("parskip"), "{tex}");
        for (words, flush) in [
            ("Alpha.", false),
            ("Beta.", false),
            ("Gamma.", true),
            ("More.", false),
            ("Epsilon.", true),
        ] {
            let has = tex.contains(&format!("\\noindent {words}"));
            assert_eq!(has, flush, "{words}: {tex}");
        }
        let web = String::from_utf8(file(ExportFormat::Html)).unwrap();
        assert!(web.contains("p + p { text-indent: 1.5em; }"), "{web}");

        // Every one of them, also under a heading (#551).
        let all = text.replace("1.5em", "(amount: 1.5em, all: true)");
        let folder = Folder::new("all-first-lines", &[("main.typ", &all)]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        assert!(!word.contains("w:firstLine=\"0\""), "{word}");
        let tex = docx_part(&file(ExportFormat::Latex), "main.tex");
        assert!(tex.contains("\\usepackage{indentfirst}"), "{tex}");
        assert!(!tex.contains("\\noindent "), "{tex}");
        let web = String::from_utf8(file(ExportFormat::Html)).unwrap();
        assert!(web.contains("body > p { text-indent: 1.5em; }"), "{web}");

        // One with a space between them says so.
        let folder = Folder::new("spaced", &[("main.typ", "Alpha.\n\nBeta.\n")]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        assert!(!word.contains("BodyText"), "{word}");
        let tex = docx_part(&file(ExportFormat::Latex), "main.tex");
        assert!(tex.contains("\\usepackage{parskip}"), "{tex}");
    }

    /// (#544)
    #[test]
    fn a_table_to_fill_in_has_all_its_lines_in_latex() {
        let tex = |table: &str| {
            let folder = Folder::new("fill-in", &[("main.typ", table)]);
            let mut compiler = open(&folder);
            docx_part(
                &compiler.export(&ExportFormat::Latex).unwrap().remove(0),
                "main.tex",
            )
        };
        let sheet =
            tex("#table(columns: (1fr, 1fr), [State], [Drawing], [Solid], [], [Gas], [#v(2cm)])\n");
        assert!(sheet.contains("{|X|X|}"), "{sheet}");
        assert_eq!(sheet.matches("\\hline").count(), 4, "{sheet}");
        let full = tex("#table(columns: (1fr, 1fr), [State], [Tide], [Solid], [Low], [Gas], [])\n");
        assert!(full.contains("{XX}"), "{full}");
        // Large letters keep clear of the edge of their colour.
        let large =
            tex("#table(columns: 1, table.cell(fill: rgb(\"#1f3864\"))[#text(size: 2em)[Gull]])\n");
        assert!(large.contains("{1F3864}\\rule{0pt}{1.8em}"), "{large}");
        // A cell over two columns is as wide as they are, which three times the
        // room at a side of a cell makes up for here.
        let wide = tex(
            "#table(columns: (1fr, 3fr, 2fr), [a], [b], [c], [d], table.cell(colspan: 2)[e])\n",
        );
        let cell = "p{\\dimexpr\\linewidth*833/1000-3.00\\tabcolsep\\relax}";
        assert!(wide.contains(cell), "{wide}");
    }

    #[test]
    fn a_justified_word_document_does_not_pull_short_lines_apart() {
        let text = "#set par(justify: true)\n\n#outline()\n\n= One\n\nQuay House \\ Port Ellis\n";
        let folder = Folder::new("docx-justified", &[("main.typ", text)]);
        let file = open(&folder).export(&ExportFormat::Docx).unwrap().remove(0);
        let styles = docx_part(&file, "word/styles.xml");
        for name in ["TOC1", "TOC5", "CodeBlock", "Footer", "TableGrid"] {
            let id = format!("w:styleId=\"{name}\"");
            let style = styles.lines().find(|l| l.contains(&id)).unwrap();
            assert!(style.contains("<w:jc w:val=\"left\"/></w:pPr>"), "{style}");
        }
        let settings = docx_part(&file, "word/settings.xml");
        assert!(settings.contains("<w:doNotExpandShiftReturn/>"));
    }

    #[test]
    fn a_tables_cells_keep_the_side_they_are_on() {
        let text = "#figure(table(columns: 3, align: (left, right, auto), table.header([Port], [*Boats*], [Rule]), [Ellis], [42], [None], [Garrow], [9], table.cell(align: center)[By word of mouth]), caption: [Ports])\n\n#table(columns: 1, [Plain])\n";
        let folder = Folder::new("sides-of-cells", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        let of = |words: &str| {
            let at = word.find(&format!(">{words}<")).unwrap();
            let cell = word[..at].rfind("<w:tc>").unwrap();
            word[cell..at]
                .split_once("<w:jc w:val=\"")
                .map(|(_, s)| s.split_once('"').unwrap().0)
        };
        assert_eq!(of("Boats"), Some("right"), "{word}");
        assert_eq!(of("42"), Some("right"), "{word}");
        assert_eq!(of("Garrow"), Some("left"), "{word}");
        assert_eq!(of("By word of mouth"), Some("center"), "{word}");
        assert_eq!(of("None"), None, "{word}");
        // Programs that keep to the widths have more room for longer words.
        let widths: Vec<usize> = word
            .split("<w:gridCol w:w=\"")
            .skip(1)
            .map(|s| s.split_once('"').unwrap().0.parse().unwrap())
            .collect();
        assert!(widths[2] > 2 * widths[1], "{widths:?}");
        // A heading of the table is still in bold.
        let port = word.find(">Port<").unwrap();
        assert!(word[port - 60..port].contains("<w:b/>"), "{word}");
        // In the middle with its caption, when it is a figure.
        let tables: Vec<_> = word.split("<w:tbl>").skip(1).collect();
        let settings = |t: &str| t.split_once("</w:tblPr>").unwrap().0.contains("w:jc");
        assert!(settings(tables[0]) && !settings(tables[1]), "{word}");

        let web = String::from_utf8(file(ExportFormat::Html)).unwrap();
        assert!(
            web.contains("<td style=\"text-align: right\">42</td>"),
            "{web}"
        );
        assert!(web.contains("<td>None</td>"), "{web}");
        let latex = docx_part(&file(ExportFormat::Latex), "main.tex");
        assert!(latex.contains("\\begin{tabular}{lrl}"), "{latex}");
    }

    #[test]
    fn latex_keeps_the_columns_of_a_table_with_merged_cells() {
        let text = "#table(columns: 3, table.header(table.cell(rowspan: 2)[Port], table.cell(colspan: 2)[Boats], [Sail], [Motor]), [Ellis], [3], [42], table.cell(rowspan: 2, colspan: 2, align: center)[Shut], [9], [8])\n";
        let folder = Folder::new("latex-merged", &[("main.typ", text)]);
        let file = open(&folder)
            .export(&ExportFormat::Latex)
            .unwrap()
            .remove(0);
        let tex = docx_part(&file, "main.tex");
        let rows: Vec<_> = tex.lines().filter(|l| l.ends_with(" \\\\")).collect();
        assert_eq!(
            rows,
            [
                "\\multirow{2}{=}{\\textbf{Port}} & \\multicolumn{2}{p{\\dimexpr\\linewidth*2/3-2\\tabcolsep\\relax}}{\\textbf{Boats}} \\\\",
                " & \\textbf{Sail} & \\textbf{Motor} \\\\",
                "Ellis & 3 & 42 \\\\",
                "\\multicolumn{2}{>{\\centering\\arraybackslash}p{\\dimexpr\\linewidth*2/3-2\\tabcolsep\\relax}}{\\multirow{2}{=}{Shut}} & 9 \\\\",
                " &  & 8 \\\\",
            ],
            "{tex}"
        );
    }

    #[test]
    fn a_word_document_starts_pages_where_the_document_does() {
        let text =
            "One.\n\n#pagebreak()\n\n== Two\n\nThree.\n\n#pagebreak(to: \"odd\")\n#outline()\n";
        let folder = Folder::new("docx-pages", &[("main.typ", text)]);
        let file = open(&folder).export(&ExportFormat::Docx).unwrap().remove(0);
        let doc = docx_part(&file, "word/document.xml");
        assert_eq!(doc.matches("<w:pageBreakBefore/>").count(), 1, "{doc}");
        // Only a section can start on a right-hand page.
        assert_eq!(doc.matches("<w:type w:val=\"oddPage\"/>").count(), 1);
        let two = doc.find(">Two<").unwrap();
        let near = doc[..two].rfind("<w:pageBreakBefore/>").unwrap();
        assert!(!doc[near..two].contains("</w:p>"), "{doc}");
    }

    #[test]
    fn a_word_document_has_links_that_land_and_footnotes_of_its_own() {
        let text = "#set heading(numbering: \"1.\")\n#set text(lang: \"en\", region: \"GB\")\n#outline()\n= Plan#footnote[In a heading.] <the-plan>\nSee @the-plan and @trees.#footnote[Go to #link(\"https://example.org\")[the site], or @the-plan.#footnote[Inside.]] Again#footnote[Twice.]<twice> and @twice.\n\n#figure(table(columns: 2, table.header[Name][Count], [Ash#footnote[In a cell.]], [3]), caption: [Trees]) <trees>\n";
        let folder = Folder::new("export-docx-notes", &[("main.typ", text)]);
        let files = open(&folder).export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&files[0], "word/document.xml");
        let notes = docx_part(&files[0], "word/footnotes.xml");

        // Every link inside the document has a bookmark to land on, under
        // a name Word takes, and no two are alike.
        let all = format!("{doc}{notes}");
        let after = |text: &str, mark: &str| -> Vec<String> {
            text.split(mark)
                .skip(1)
                .map(|s| s.split('"').next().unwrap().to_owned())
                .collect()
        };
        let mut anchors = after(&all, "w:anchor=\"");
        // The heading and the table are pointed to by their numbers.
        let fields = all.split(" REF ").skip(1);
        anchors.extend(fields.map(|f| f.split(' ').next().unwrap().to_owned()));
        let names = after(&all, "w:name=\"");
        assert_eq!(anchors.len(), 4, "{all}");
        for anchor in &anchors {
            assert!(names.contains(anchor), "nothing called {anchor}: {all}");
        }
        assert!(names.contains(&"the_plan".to_owned()), "{names:?}");
        for list in [&names, &after(&all, "<w:bookmarkStart w:id=\"")] {
            assert_eq!(list.iter().collect::<HashSet<_>>().len(), list.len());
        }

        // The notes are Word's: one mark each, none in the contents, and
        // no copy of them at the end.
        assert_eq!(doc.matches("<w:footnoteReference ").count(), 4, "{doc}");
        let contents = &doc[..doc.find("w:name=\"the_plan\"").unwrap()];
        assert!(!contents.contains("footnoteReference"), "{contents}");
        assert!(!doc.contains("In a heading."), "{doc}");
        assert_eq!(notes.matches("<w:footnoteRef/>").count(), 4, "{notes}");
        assert!(notes.contains("In a heading.") && notes.contains("In a cell."));
        // A note in a note, which Word does not allow, is kept in brackets.
        assert!(notes.contains(" [Inside.]"), "{notes}");
        // The second mark of one note repeats its number.
        assert!(
            doc.contains("NOTEREF _Note3 ") && doc.contains("w:name=\"_Note3\""),
            "{doc}"
        );
        // A note's own links are listed beside the notes.
        let rels = docx_part(&files[0], "word/_rels/footnotes.xml.rels");
        assert!(rels.contains("https://example.org"), "{rels}");
        assert!(!docx_part(&files[0], "word/_rels/document.xml.rels").contains("example.org"));

        // Word opens it as a current document, in its language, with the
        // usual space inside table cells and captions under their tables.
        let settings = docx_part(&files[0], "word/settings.xml");
        assert!(
            settings.contains("w:name=\"compatibilityMode\"") && settings.contains("w:val=\"15\"")
        );
        let styles = docx_part(&files[0], "word/styles.xml");
        assert!(styles.contains("<w:lang w:val=\"en-GB\"/>"), "{styles}");
        assert!(styles.contains("<w:tblCellMar>"), "{styles}");
        assert!(
            doc.contains("</w:tbl><w:p><w:pPr><w:pStyle w:val=\"Caption\"/>"),
            "{doc}"
        );
    }

    /// Issue #214: Word can bring the contents up to date, and has the pages
    /// they were on when the document was drawn.
    #[test]
    fn words_that_are_laid_out_on_the_page_are_in_every_file() {
        let calls = [
            "#align(center)[Middle]\n\n#align(right + bottom)[Edge]\n\n#pad(x: 1cm)[Pad]",
            "#columns(2)[Columns]\n\n#grid(columns: 2, grid.header[Head], [Left], [Right])",
            "#stack(dir: ltr, [Stack], 1cm, [Pile])\n\n#place(top)[Place]\n\n#move(dx: 1cm)[Move]",
            "#rotate(9deg)[Turn]\n\n#scale(50%)[Scale]\n\n#skew(ax: 5deg)[Skew]\n\n#rect[Rect]",
            "#square[Square]\n\n#circle[Circle]\n\n#ellipse[Ellipse]\n\n#layout(size => [Room])",
            "#hide[Hidden]\n\n#html.frame(align(center, rect(width: 3cm)))",
        ];
        let folder = Folder::new("export-laid-out", &[("main.typ", &calls.join("\n\n"))]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        let web = String::from_utf8(file(ExportFormat::Html)).unwrap();
        let book = docx_part(&file(ExportFormat::Epub), "book/text-001.xhtml");
        let latex = docx_part(&file(ExportFormat::Latex), "main.tex");
        let words = "Middle Edge Pad Columns Head Left Right Stack Pile Place Move Turn Scale Skew Rect Square Circle Ellipse Room";
        for text in [&word, &web, &book, &latex] {
            let mut from = 0;
            for w in words.split(' ') {
                let found = text[from..].find(w);
                from += found.unwrap_or_else(|| panic!("{w} is not in its place: {text}"));
            }
            assert!(!text.contains("Hidden"));
        }
        for side in ["center", "right"] {
            assert_eq!(
                word.matches(&format!("<w:jc w:val=\"{side}\"/>")).count(),
                1
            );
            for text in [&web, &book] {
                assert!(
                    text.contains(&format!("style=\"text-align: {side}\"")),
                    "{text}"
                );
            }
        }
        assert!(
            latex.contains("\\begin{center}\nMiddle\n\\end{center}"),
            "{latex}"
        );
        assert!(
            latex.contains("\\begin{flushright}\nEdge\n\\end{flushright}"),
            "{latex}"
        );
    }

    #[test]
    fn a_heading_laid_out_on_the_page_stays_a_heading() {
        let text = "= #align(center)[Title *one*]\n#align(center)[Middle #align(left)[Edge]]\n\n*#align(right)[Bold]*\n\n#table(table.header[#align(center)[Head]], [Cell])\n";
        let folder = Folder::new("export-laid-out-heading", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let mut file = |format| compiler.export(&format).unwrap().remove(0);
        let word = docx_part(&file(ExportFormat::Docx), "word/document.xml");
        let latex = docx_part(&file(ExportFormat::Latex), "main.tex");
        let heading = word
            .split("<w:p>")
            .find(|p| p.contains("Heading1"))
            .unwrap();
        for part in ["Title ", ">one<", "<w:jc w:val=\"center\"/>"] {
            assert!(heading.contains(part), "{word}");
        }
        assert_eq!(word.matches("<w:jc w:val=\"left\"/>").count(), 1, "{word}");
        for part in [
            "\\section{Title \\textbf{one}}",
            "\\begin{flushleft}\nEdge\n\\end{flushleft}",
            "\\textbf{Bold}",
            "\\textbf{Head}",
        ] {
            assert!(latex.contains(part), "{part} is not in {latex}");
        }
    }

    #[test]
    fn the_contents_are_a_table_of_contents_to_word() {
        let text = "#outline()\n#outline(title: none, target: figure)\n= Tides#footnote[A note.] and *winds*\n#pagebreak()\n== High water\n#figure(rect(), caption: [A quay])\n#pagebreak()\n= Repairs\n";
        let word = |text: &str| {
            let folder = Folder::new("export-docx-contents", &[("main.typ", text)]);
            let mut compiler = open(&folder);
            compiler.compile(&HashSet::new());
            let files = compiler.export(&ExportFormat::Docx).unwrap();
            docx_part(&files[0], "word/document.xml")
        };
        /// The words of each paragraph in `style`, with its page after them.
        fn entries(doc: &str, style: &str) -> Vec<String> {
            let mark = format!("<w:pStyle w:val=\"{style}\"/>");
            doc.split(mark.as_str())
                .skip(1)
                .map(|p| {
                    let p = &p[..p.find("</w:p>").unwrap()];
                    p.replace("<w:tab/>", "<w:t>|</w:t>")
                        .split("<w:t")
                        .skip(1)
                        .map(|t| {
                            t[t.find('>').unwrap() + 1..]
                                .split("</w:t>")
                                .next()
                                .unwrap()
                        })
                        .collect()
                })
                .collect()
        }
        let doc = word(text);
        assert_eq!(
            entries(&doc, "TOC1"),
            ["Tides and winds|1", "Repairs|3", "Figure\u{a0}1: A quay|2"]
        );
        assert_eq!(entries(&doc, "TOC2"), ["High water|2"]);
        // Its title is no heading, or it would be in the list next time.
        assert_eq!(entries(&doc, "TOCHeading"), ["Contents"]);
        assert_eq!(doc.matches(" TOC \\o &quot;1-3&quot; ").count(), 1, "{doc}");
        for part in ["begin", "separate", "end"] {
            let mark = format!("w:fldCharType=\"{part}\"");
            // One for each page, one for each list, and the figure's number.
            assert_eq!(doc.matches(&mark).count(), 7, "{part}: {doc}");
        }

        // One with fewer levels keeps to them, and one that leaves a heading
        // out is not Word's to write again, though its pages are.
        let short = word(&text.replacen("#outline()", "#outline(depth: 1)", 1));
        assert!(short.contains(" TOC \\o &quot;1-1&quot; "), "{short}");
        let hidden = word(&format!("{text}#heading(outlined: false)[Hidden]\n"));
        assert!(!hidden.contains(" TOC \\o"), "{hidden}");
        assert_eq!(entries(&hidden, "TOC2"), ["High water|2"]);

        // Words that a caption, and a heading the list leaves out, have too,
        // and marks that only the page curls.
        let same = "#outline(depth: 1)\n= One\n== Summary\n#figure(rect(), caption: [Summary])\n#pagebreak()\n= Don't \"panic\"\n#pagebreak()\n= Summary\n";
        assert_eq!(
            entries(&word(same), "TOC1"),
            ["One|1", "Don\u{2019}t \u{201c}panic\u{201d}|2", "Summary|3"]
        );
    }

    #[test]
    fn lists_keep_their_numbers_in_word_and_latex() {
        let text = "+ One\n  - Why\n    + In\n+ Two\n  - Why\n    + Again\n\nWords\n\n3. Three\n+ Four\n7. Seven\n  3. Inner\n\nWords\n\n#enum(start: 5)[Five][Six]\n\nWords\n\n#enum(reversed: true)[Last][First]\n\nWords\n\n9999999999. Order\n";
        let folder = Folder::new("export-numbers", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let word = compiler.export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&word[0], "word/document.xml");
        let numbering = docx_part(&word[0], "word/numbering.xml");
        /// What is between the first `from` in `text` and the `to` after it.
        fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
            let rest = &text[text.find(from).unwrap() + from.len()..];
            &rest[..rest.find(to).unwrap()]
        }
        // Each item's level, and where its run of numbers starts.
        let runs: Vec<_> = doc
            .split("<w:ilvl w:val=\"")
            .skip(1)
            .map(|item| {
                let level = item[..1].to_owned();
                let id = between(item, "<w:numId w:val=\"", "\"");
                let num = between(&numbering, &format!("<w:num w:numId=\"{id}\">"), "</w:num>");
                assert!(
                    num.contains(&format!("<w:lvlOverride w:ilvl=\"{level}\">")),
                    "{num}"
                );
                let start = between(num, "<w:startOverride w:val=\"", "\"").to_owned();
                (
                    between(item, "<w:t xml:space=\"preserve\">", "<").to_owned(),
                    id.to_owned(),
                    start,
                )
            })
            .collect();
        let start = |words: &str| runs.iter().find(|r| r.0 == words).unwrap().clone();
        assert_eq!(start("One").1, start("Two").1);
        assert_ne!(start("In").1, start("Again").1);
        assert_eq!(start("Three").2, "3");
        assert_eq!(start("Three").1, start("Four").1);
        assert_eq!(start("Seven").2, "7");
        assert_eq!(start("Inner").2, "3");
        assert_eq!(start("Five").2, "5");
        assert_eq!(start("Five").1, start("Six").1);
        assert_eq!(
            (start("Last").2, start("First").2),
            ("2".into(), "1".into())
        );
        // More than Word can count to.
        assert_eq!(start("Order").2, "1");
        assert!(!numbering.contains("lowerLetter") && !numbering.contains("lowerRoman"));

        let latex = compiler.export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&latex[0], "main.tex");
        assert!(
            tex.contains("\\setcounter{enumi}{2}\\item Three\n\\item Four"),
            "{tex}"
        );
        for part in [
            "\\setcounter{enumi}{6}\\item",
            "\\setcounter{enumii}{2}\\item Inner",
            "\\setcounter{enumi}{4}\\item Five\n\\item Six",
            "\\setcounter{enumi}{1}\\item Last\n\\setcounter{enumi}{0}\\item First",
            "\\begin{enumerate}\n\\item Order",
        ] {
            assert!(tex.contains(part), "{part} is not in {tex}");
        }
    }

    #[test]
    fn lists_keep_their_letters_in_every_export() {
        // The second list is in a list with bullets, which has no number of
        // its own, and the last one says nothing.
        let text = "#set enum(numbering: \"(1.a.i)\")\n+ One\n  + Two\n    + Three\n\n#set enum(numbering: \"A.\")\n- Dot\n  + Four\n\n#set enum(numbering: \"1.\")\n+ Five\n  + Six\n";
        let folder = Folder::new("export-letters", &[("main.typ", text)]);
        let mut compiler = open(&folder);

        let page = compiler.export(&ExportFormat::Html).unwrap().remove(0);
        let page = String::from_utf8(page).unwrap();
        assert!(!page.contains("data-list"), "{page}");
        for part in [
            "<ol data-before=\"(\" data-after=\")\" style=\"list-style-type: quoin-list-1\">",
            "<ol type=\"a\" data-before=\"(\" data-after=\")\" style=\"list-style-type: quoin-list-2\">",
            "<ol type=\"i\"",
            "<ol type=\"A\">",
            "@counter-style quoin-list-3{system:extends lower-roman;prefix:\"\\28 \";suffix:\"\\29 \\20 \"}",
        ] {
            assert!(page.contains(part), "{part} is not in {page}");
        }
        assert_eq!(page.matches("<ol>").count(), 2, "{page}");

        let book = compiler.export(&ExportFormat::Epub).unwrap();
        assert!(docx_part(&book[0], "book/book.css").contains("@counter-style quoin-list-2"));

        let word = compiler.export(&ExportFormat::Docx).unwrap();
        let numbering = docx_part(&word[0], "word/numbering.xml");
        for (format, shown) in [
            ("decimal", "(%1)"),
            ("lowerLetter", "(%2)"),
            ("lowerRoman", "(%3)"),
            ("upperLetter", "%2."),
            ("decimal", "%1."),
        ] {
            let part = format!("<w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{shown}\"/>");
            assert!(numbering.contains(&part), "{part} is not in {numbering}");
        }

        let latex = compiler.export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&latex[0], "main.tex");
        for part in [
            "\\renewcommand{\\labelenumi}{(\\arabic{enumi})}\n\\item One",
            "\\begin{enumerate}\n\\item Two",
            "\\renewcommand{\\labelenumiii}{(\\roman{enumiii})}\n\\item Three",
            "\\renewcommand{\\labelenumi}{\\Alph{enumi}.}\n\\item Four",
            "\\renewcommand{\\labelenumii}{\\arabic{enumii}.}\n\\item Six",
        ] {
            assert!(tex.contains(part), "{part} is not in {tex}");
        }
        assert_eq!(tex.matches("{\\labelenumi}").count(), 2, "{tex}");
        // LaTeX has no letter after z.
        let text = "#set enum(numbering: \"(a)\")\n25. Y\n+ Z\n+ AA\n+ AB\n";
        let folder = Folder::new("export-letters-far", &[("main.typ", text)]);
        let latex = open(&folder).export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&latex[0], "main.tex");
        let part =
            "\\setcounter{enumi}{24}\\item Y\n\\item Z\n\\item[{(aa)}] AA\n\\item[{(ab)}] AB\n";
        assert!(tex.contains(part), "{tex}");

        let slides = compiler.export(&ExportFormat::Pptx).unwrap();
        let slide = docx_part(&slides[0], "ppt/slides/slide1.xml");
        for form in [
            "arabicParenBoth",
            "alphaLcParenBoth",
            "romanLcParenBoth",
            "alphaUcPeriod",
            "arabicPeriod",
        ] {
            assert!(slide.contains(form), "{form} is not in {slide}");
        }
    }

    #[test]
    fn a_word_document_counts_its_footnotes_the_way_the_document_does() {
        // On a web page Typst counts the heading's note in the contents list
        // too, so the first mark in the text is a \u{201c}b\u{201d}.
        let text = "#set footnote(numbering: \"a\")\n#outline()\n= Plan#footnote[In a heading.]\nText#footnote[Twice.]<twice> and @twice.\n";
        let folder = Folder::new("export-docx-letters", &[("main.typ", text)]);
        let files = open(&folder).export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&files[0], "word/document.xml");
        assert!(doc.contains("<w:numFmt w:val=\"lowerLetter\"/>"), "{doc}");
        // The second mark of a note shows what Word gives the first.
        let again = &doc[doc.find("NOTEREF _Note2 ").unwrap()..];
        assert!(
            again[..again.find("</w:fldSimple>").unwrap()].contains("<w:t>b</w:t>"),
            "{again}"
        );
    }

    #[test]
    fn a_link_in_a_link_is_part_of_the_outer_one() {
        let text = "= One\n\n#link(\"https://a.org/issues/232]\")[Read #link(\"https://b.org\")[*this*] now#footnote[Aside.]].\n";
        let folder = Folder::new("export-links", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let page = compiler.export(&ExportFormat::Html).unwrap();
        let page = String::from_utf8(page[0].clone()).unwrap();
        let link = page.split_once("<a href=\"https://a.org/issues/232%5D\">");
        let link = link.unwrap().1.split_once("</a>").unwrap();
        assert_eq!(link.0, "Read <strong>this</strong> now", "{page}");
        assert!(!page.contains("b.org"), "{page}");
        // The footnote's mark is a link of its own, after it.
        assert!(link.1.trim_start().starts_with("<sup"), "{page}");
        let word = compiler.export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&word[0], "word/document.xml");
        assert_eq!(doc.matches("<w:hyperlink ").count(), 1, "{doc}");
        assert_eq!(doc.matches("<w:footnoteReference ").count(), 1, "{doc}");
    }

    #[test]
    fn a_link_in_a_link_can_still_be_linked_to() {
        let text = "#link(\"https://a.org\")[See #link(\"https://b.org\")[this]<spot>] and #link(<spot>)[back].\n";
        let folder = Folder::new("export-link-place", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let page = compiler.export(&ExportFormat::Html).unwrap();
        let page = String::from_utf8(page[0].clone()).unwrap();
        assert!(
            page.contains("See <span id=\"spot\">this</span></a>"),
            "{page}"
        );
        assert!(page.contains("<a href=\"#spot\">back</a>"), "{page}");
        let word = compiler.export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&word[0], "word/document.xml");
        assert!(doc.contains("<w:hyperlink w:anchor="), "{doc}");
    }

    #[test]
    fn a_word_table_keeps_cells_in_their_columns() {
        let text = "#table(columns: 3, table.cell(colspan: 2)[wide], [c], [d], table.cell(rowspan: 2, colspan: 2)[tall], [g], [h])\n";
        let folder = Folder::new("export-docx-spans", &[("main.typ", text)]);
        let files = open(&folder).export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&files[0], "word/document.xml");
        // Each row's cells cover all three columns.
        let rows: Vec<Vec<usize>> = doc
            .split("<w:tr>")
            .skip(1)
            .map(|row| {
                row.split("<w:tc>")
                    .skip(1)
                    .map(|cell| {
                        cell.split_once("<w:gridSpan w:val=\"")
                            .map_or(1, |(_, n)| n[..1].parse().unwrap())
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            rows,
            [vec![2, 1], vec![1, 2], vec![1, 2], vec![1, 1, 1]],
            "{doc}"
        );
        assert_eq!(doc.matches("<w:vMerge w:val=\"restart\"/>").count(), 1);
        assert_eq!(doc.matches("<w:vMerge/>").count(), 1);
        // Some programs pass over a table whose columns have no width.
        assert_eq!(doc.matches("<w:gridCol w:w=\"3008\"/>").count(), 3);
    }

    #[test]
    fn latex_comes_as_a_zip_with_main_tex_maths_and_pictures() {
        use base64::Engine as _;
        let text = "#set document(title: [Notes])\n#set heading(numbering: \"1.\")\n= Notes\nCosts 5% & up_to *bold* $x^2 + y_1 = 1/2$ see @plan.\n\n== Plan <plan>\n- first\n+ one\n\n$ sum_(i=1)^n i = (n(n+1))/2 $\n\n#table(columns: 2, table.header[Name][Count], [Ash], [3])\n\n#figure(image(\"dot.png\", alt: \"A red dot\"), caption: [A dot])\n\n#image(\"line.svg\", alt: \"A drawn line\")\n";
        let line = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"40\" height=\"20\"/></svg>";
        let folder = Folder::new("export-latex", &[("main.typ", text), ("line.svg", line)]);
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==")
            .unwrap();
        fs::write(folder.path().join("dot.png"), png).unwrap();
        let mut compiler = open(&folder);
        let files = compiler.export(&ExportFormat::Latex).unwrap();
        assert_eq!(files.len(), 1);
        let tex = docx_part(&files[0], "main.tex");
        assert!(tex.contains("\\title{Notes}"), "{tex}");
        assert!(tex.contains("Plan}\\label{plan}"), "{tex}");
        assert!(tex.contains("5\\% \\& up\\_to \\textbf{bold}"), "{tex}");
        assert!(tex.contains("Section~\\ref{plan}"), "{tex}");
        assert!(tex.contains("$x^2 + y_1 = \\frac{1}{2}$"), "{tex}");
        assert!(tex.contains("\\frac{"), "{tex}");
        assert!(tex.contains("\\[ "), "{tex}");
        assert!(
            tex.contains("\\begin{itemize}") && tex.contains("\\begin{enumerate}"),
            "{tex}"
        );
        assert!(
            tex.contains("\\begin{tabular}{ll}")
                && tex.contains("\\textbf{Name} & \\textbf{Count}"),
            "{tex}"
        );
        assert!(
            tex.contains(",alt={A red dot}]{pictures/picture1.png}"),
            "{tex}"
        );
        assert!(tex.contains("\\caption{A dot}"), "{tex}");
        assert!(tex.trim_end().ends_with("\\end{document}"), "{tex}");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&files[0])).unwrap();
        assert!(zip.by_name("pictures/picture1.png").is_ok());
        // LaTeX can't take an SVG, so a drawing goes as PNG at its own size.
        assert!(
            tex.contains("[width=30.0pt,alt={A drawn line}]{pictures/picture2.png}"),
            "{tex}"
        );
        assert!(zip.by_name("pictures/picture2.png").is_ok());
    }

    #[test]
    fn lines_a_template_sets_apart_stay_apart_in_a_latex_file() {
        let text = "#block[Robin Vale]\n#block[School of _Ocean_ Sciences]\nText.\n\n- #block[An item]\n\n#table(columns: 2, block[Cell], [b])\n";
        let folder = Folder::new("export-latex-blocks", &[("main.typ", text)]);
        let files = open(&folder).export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&files[0], "main.tex");
        assert!(
            tex.contains("\n\nRobin Vale\n\nSchool of \\emph{Ocean} Sciences\n\nText.\n\n"),
            "{tex}"
        );
        assert!(tex.contains("An item\n"), "{tex}");
    }

    #[test]
    fn a_latex_file_has_footnotes_of_its_own() {
        let text = "#set footnote(numbering: \"a\")\n#outline()\n= Plan#footnote[In a heading.]\nText#footnote[Twice, 5% off.#footnote[Inside.]]<twice> and @twice.\n\n#figure(table(columns: 2, table.header[Name][Count], [Ash#footnote[In a cell.]], [3]), caption: [Trees#footnote[In a caption.]])\n\nLast#footnote[One.\n\nTwo.].\n";
        let folder = Folder::new("export-latex-notes", &[("main.typ", text)]);
        let files = open(&folder).export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&files[0], "main.tex");
        for part in [
            "\\renewcommand{\\thefootnote}{\\alph{footnote}}",
            "\\section[{Plan}]{Plan\\protect\\footnote{In a heading.}}",
            "Text\\footnote{Twice, 5\\% off. [Inside.]} and\\footnotemark[2].",
            "Ash\\protect\\footnotemark[3]",
            "\\caption[{Trees}]{Trees\\protect\\footnotemark[4]}",
            "\\end{table}\n\\footnotetext[3]{In a cell.}\n\\footnotetext[4]{In a caption.}\n\\setcounter{footnote}{4}",
            "Last\\footnote{One.\\par Two.}.",
        ] {
            assert!(tex.contains(part), "{part} is not in {tex}");
        }
        assert_eq!(tex.matches("In a heading").count(), 1, "{tex}");
        assert!(tex.trim_end().ends_with(".\n\n\\end{document}"), "{tex}");
    }

    #[test]
    fn footnotes_in_awkward_places_are_kept_in_a_latex_file() {
        let text = "#title[Tides#footnote[Paid for by _us_.]]\n= #underline[Plan#footnote[Under a heading.]]\n#underline[See this#footnote[Source.]] and #strike[that#footnote[Gone.]].\n\nRound#footnote[A #footnote[B, see @b]<b>]\n\nLook#footnote[At this #image(\"dot.png\", alt: \"A dot\")].\n";
        use base64::Engine as _;
        let folder = Folder::new("export-latex-odd-notes", &[("main.typ", text)]);
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==")
            .unwrap();
        fs::write(folder.path().join("dot.png"), png).unwrap();
        let files = open(&folder).export(&ExportFormat::Latex).unwrap();
        let tex = docx_part(&files[0], "main.tex");
        for part in [
            "\\title{Tides\\thanks{Paid for by \\emph{us}.}}",
            "\\section[{\\uline{Plan}}]{\\uline{Plan\\protect\\footnotemark[1]}}\n\\footnotetext[1]{Under a heading.}\n\\setcounter{footnote}{1}\n",
            "\\uline{See this\\protect\\footnotemark[2]}\\footnotetext[2]{Source.}\\setcounter{footnote}{2} and \\sout{that\\protect\\footnotemark[3]}\\footnotetext[3]{Gone.}\\setcounter{footnote}{3}.",
            "Round\\footnote{A [B, see]}",
            "%\n}.",
        ] {
            assert!(tex.contains(part), "{part} is not in {tex}");
        }
    }

    #[test]
    fn a_book_has_a_file_for_each_chapter_and_links_between_them() {
        let text = "#set document(title: [Tea & time], author: \"A. Writer\", keywords: (\"tea\",))\n#set text(lang: \"en\", region: \"GB\")\n#set heading(numbering: \"1.\")\n#title()\n= First <first>\nSee @second.#footnote[A note.] $x^2$ #link(\"notes.pdf\")[beside] #link(\"https://example.org/a b\")[site]\n== Part\n#image(\"dot.svg\", alt: \"A dot\")\n#image(\"dot.svg\", alt: \"A dot\")\n= Second <second>\nBack to @first.\n#html.elem(\"script\")[alert(1)]\n#html.frame(circle(radius: 4pt))\n";
        let dot = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
        let folder = Folder::new("export-epub", &[("main.typ", text), ("dot.svg", dot)]);
        let mut compiler = open(&folder);
        let files = compiler.export(&ExportFormat::Epub).unwrap();
        assert_eq!(files.len(), 1);
        let book = &files[0];
        // The type comes first and unpacked, at a fixed place in the file.
        assert_eq!(&book[30..58], b"mimetypeapplication/epub+zip");

        // The title page, two chapters and the notes.
        let first = docx_part(book, "book/text-002.xhtml");
        let second = docx_part(book, "book/text-003.xhtml");
        let notes = docx_part(book, "book/text-004.xhtml");
        assert!(
            docx_part(book, "book/text-001.xhtml")
                .contains("<h1 id=\"heading-1\">Tea &amp; time</h1>")
        );
        assert!(first.contains("href=\"text-003.xhtml#second\""), "{first}");
        assert!(second.contains("href=\"text-002.xhtml#first\""), "{second}");
        assert!(notes.contains("A note."), "{notes}");
        assert!(first.contains("epub:type=\"noteref\""), "{first}");
        assert!(first.contains("<math xmlns="), "{first}");
        // A file beside the document is not in the book; a site is a link.
        assert!(first.contains("<a>beside</a>"), "{first}");
        assert!(first.contains("https://example.org/a%20b"), "{first}");
        // The same picture twice is kept once.
        assert_eq!(first.matches("src=\"pictures/picture-1.svg\"").count(), 2);
        assert_eq!(docx_part(book, "book/pictures/picture-1.svg"), dot);
        assert!(!second.contains("alert"), "{second}");
        assert!(second.contains("<svg"), "{second}");

        let contents = docx_part(book, "book/contents.xhtml");
        assert!(
            contents.contains("Tea &amp; time</a></li><li><a href=\"text-002.xhtml#first\">1. First</a><ol><li><a href=\"text-002.xhtml#heading-2\">1.1. Part</a></li></ol></li><li>"),
            "{contents}"
        );
        let package = docx_part(book, "book/package.opf");
        for part in [
            "<dc:title>Tea &amp; time</dc:title>",
            "<dc:creator>A. Writer</dc:creator>",
            "<dc:subject>tea</dc:subject>",
            "<dc:language>en-GB</dc:language>",
            "href=\"text-002.xhtml\" media-type=\"application/xhtml+xml\" properties=\"mathml\"",
            "href=\"text-003.xhtml\" media-type=\"application/xhtml+xml\" properties=\"svg\"",
            ">MathML</meta>",
        ] {
            assert!(package.contains(part), "no {part} in {package}");
        }
        // The drawing has no words to stand for it, and the book says so.
        assert!(!package.contains(">alternativeText<"), "{package}");
        // The same book again is the same book to a reading app.
        let id = |p: &str| {
            let at = p.find("urn:uuid:").unwrap();
            p[at..at + 45].to_owned()
        };
        compiler
            .set_source("main.typ", &text.replace("Back to", "Again to"))
            .unwrap();
        let again = compiler.export(&ExportFormat::Epub).unwrap();
        assert_eq!(id(&package), id(&docx_part(&again[0], "book/package.opf")));
    }

    #[test]
    fn slides_start_at_headings_and_hold_what_is_under_them() {
        let long = "Words that go on. ".repeat(120);
        let text = format!(
            "#set document(title: [Tea], author: \"A. Writer\")\n#title()\n= Why <why>\n- Warm#footnote[In winter.]\n  - Very\n+ One\n+ Two\n\nSee @how and $x^2$.\n= Growing\n#set heading(numbering: \"1.\")\n== How <how>\nLook:\n#figure(image(\"dot.svg\", alt: \"A dot\"), caption: [Dots])\n#table(columns: 2, table.header[A][B], [1], [2], table.cell(colspan: 2)[wide])\n== Long\n{long}\n"
        );
        let dot = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
        let folder = Folder::new("export-pptx", &[("main.typ", &text), ("dot.svg", dot)]);
        let files = open(&folder).export(&ExportFormat::Pptx).unwrap();
        let deck = &files[0];
        let slide = |n: usize| docx_part(deck, &format!("ppt/slides/slide{n}.xml"));

        // The title slide, with who wrote it.
        assert!(slide(1).contains("type=\"ctrTitle\"") && slide(1).contains("<a:t>Tea</a:t>"));
        assert!(slide(1).contains("<a:t>A. Writer</a:t>"), "{}", slide(1));
        // A slide of lists, with an equation for PowerPoint and its words
        // for programs that have none.
        let why = slide(2);
        assert!(why.contains("lvl=\"1\""), "{why}");
        assert_eq!(why.matches("buAutoNum type=\"arabicPeriod\"").count(), 4);
        assert!(why.contains("<a14:m><m:oMath"), "{why}");
        assert!(why.contains("<a:t>x²</a:t>"), "{why}");
        // The link leads to the slide the heading is on.
        let rels = docx_part(deck, "ppt/slides/_rels/slide2.xml.rels");
        assert!(rels.contains("Target=\"slide4.xml\""), "{rels}");
        // The footnote is in the speaker notes.
        assert!(rels.contains("notesSlide2.xml"), "{rels}");
        assert!(docx_part(deck, "ppt/notesSlides/notesSlide2.xml").contains("1 In winter."));
        // A heading with only headings under it divides the deck.
        assert!(slide(3).contains("Growing") && !slide(3).contains("idx=\"1\""));
        // A picture beside the text, then the table on its own.
        assert!(slide(4).contains("descr=\"A dot\""), "{}", slide(4));
        assert!(slide(4).contains("Figure\u{a0}1: Dots"), "{}", slide(4));
        assert!(slide(4).contains(" (1/2)"), "{}", slide(4));
        assert!(slide(5).contains("gridSpan=\"2\""), "{}", slide(5));
        // Long text carries on, and none of it is lost.
        let mut all = String::new();
        let mut n = 6;
        while zip::ZipArchive::new(std::io::Cursor::new(deck))
            .unwrap()
            .by_name(&format!("ppt/slides/slide{n}.xml"))
            .is_ok()
        {
            all.push_str(&slide(n));
            n += 1;
        }
        assert!(n > 7, "one slide for {} letters", long.len());
        assert_eq!(all.matches("Words that go on.").count(), 120);
    }

    #[test]
    fn a_lone_top_heading_is_the_title() {
        let text = "#set document(title: [Report])\n= Report\nBy me.\n== Summary\nShort.\n== Findings\nLong.\n";
        let folder = Folder::new("export-lone", &[("main.typ", text)]);
        let mut compiler = open(&folder);
        let book = compiler.export(&ExportFormat::Epub).unwrap();
        assert!(docx_part(&book[0], "book/text-003.xhtml").contains("Findings"));
        let contents = docx_part(&book[0], "book/contents.xhtml");
        assert_eq!(contents.matches("<ol>").count(), 1, "{contents}");
        let deck = compiler.export(&ExportFormat::Pptx).unwrap();
        let first = docx_part(&deck[0], "ppt/slides/slide1.xml");
        assert!(
            first.contains("ctrTitle") && first.contains("By me."),
            "{first}"
        );
        assert!(docx_part(&deck[0], "ppt/slides/slide3.xml").contains("Findings"));
    }

    #[test]
    fn an_empty_document_is_still_a_slide() {
        let folder = Folder::new("export-pptx-empty", &[("main.typ", "")]);
        let files = open(&folder).export(&ExportFormat::Pptx).unwrap();
        assert!(docx_part(&files[0], "ppt/presentation.xml").contains("<p:sldId id=\"256\""));
    }

    #[test]
    fn word_gets_equations_and_drawings() {
        let text = "Area $pi r^2 / 2$.\n$ sum_(i=1)^n i = sqrt(x) $\n#html.frame(circle(radius: 5pt))\n#image(\"dot.svg\", alt: \"A dot\")\n";
        let dot = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
        let folder = Folder::new("export-docx-maths", &[("main.typ", text), ("dot.svg", dot)]);
        let files = open(&folder).export(&ExportFormat::Docx).unwrap();
        let doc = docx_part(&files[0], "word/document.xml");
        for part in [
            "<m:f><m:num>",
            "<m:sSup>",
            "<m:oMathPara>",
            "<m:chr m:val=\"∑\"/>",
            "<m:rad>",
            "descr=\"A dot\"",
        ] {
            assert!(doc.contains(part), "no {part} in {doc}");
        }
        assert_eq!(doc.matches("<pic:pic").count(), 2);
    }

    #[test]
    fn an_empty_document_is_still_a_book() {
        let folder = Folder::new("export-epub-empty", &[("main.typ", "")]);
        let files = open(&folder).export(&ExportFormat::Epub).unwrap();
        assert!(docx_part(&files[0], "book/contents.xhtml").contains("text-001.xhtml"));
        assert!(docx_part(&files[0], "book/package.opf").contains("<dc:title>Untitled</dc:title>"));
    }

    #[test]
    fn pictures_come_one_to_a_page_and_match_the_preview() {
        let folder = Folder::new("export-pictures", &[("main.typ", TEXT)]);
        let mut compiler = open(&folder);
        let shown = compiler.compile(&HashSet::new()).pages.unwrap();

        let svgs = compiler.export(&ExportFormat::Svg).unwrap();
        assert_eq!(svgs.len(), 2);
        for (svg, page) in svgs.iter().zip(&shown) {
            assert_eq!(
                std::str::from_utf8(svg).unwrap(),
                page.svg.as_deref().unwrap()
            );
        }

        let pngs = compiler.export(&ExportFormat::Png { ppi: 150 }).unwrap();
        assert_eq!(pngs.len(), 2);
        let png = &pngs[0];
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!((width, height), (600, 450));
    }

    #[test]
    fn archive_and_accessible_pdfs_say_what_they_meet() {
        let folder = Folder::new("export-pdf", &[("main.typ", TEXT)]);
        let mut compiler = open(&folder);
        for (kind, mark) in [
            (PdfKind::A2b, "pdfaid:part>2<"),
            (PdfKind::A3b, "pdfaid:part>3<"),
            (PdfKind::A4, "pdfaid:part>4<"),
            (PdfKind::Ua1, "pdfuaid:part>1<"),
        ] {
            let out = compiler
                .export(&ExportFormat::Pdf {
                    standard: Some(kind),
                })
                .unwrap_or_else(|d| panic!("{kind:?}: {d:?}"));
            let pdf = String::from_utf8_lossy(&out[0]);
            assert!(pdf.starts_with("%PDF-"), "{kind:?}");
            assert!(pdf.contains(mark), "{kind:?} has no {mark}");
        }
    }

    #[test]
    fn an_accessible_pdf_without_a_title_says_why() {
        let folder = Folder::new("export-ua", &[("main.typ", "= Notes\nOne")]);
        let mut compiler = open(&folder);
        let errors = compiler
            .export(&ExportFormat::Pdf {
                standard: Some(PdfKind::Ua1),
            })
            .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|d| d.message.to_lowercase().contains("title")),
            "{errors:?}"
        );
    }
}

#[test]
fn a_picture_is_found_as_typst_finds_it_and_never_outside_the_folder() {
    let folder = Folder::new(
        "beside",
        &[
            ("doc/main.typ", "= Notes"),
            ("doc/assets/a.svg", "root"),
            ("doc/parts/assets/a.svg", "beside"),
            ("secret.svg", "outside"),
        ],
    );
    let compiler = Compiler::open(&Location::find(&folder.path().join("doc")).unwrap()).unwrap();
    let got = |from: &str, path: &str| {
        compiler
            .file_beside(from, path)
            .map(|b| String::from_utf8(b).unwrap())
    };
    assert_eq!(got("main.typ", "assets/a.svg").as_deref(), Some("root"));
    assert_eq!(
        got("parts/one.typ", "/assets/a.svg").as_deref(),
        Some("root")
    );
    assert_eq!(
        got("parts/one.typ", "assets/a.svg").as_deref(),
        Some("beside")
    );
    assert_eq!(
        got("parts/one.typ", "../assets/a.svg").as_deref(),
        Some("root")
    );
    for path in ["../secret.svg", "/../secret.svg", "gone.svg", "assets", ""] {
        assert_eq!(got("main.typ", path), None, "{path}");
    }
}

/// The last heading of a document as it is typed, with no words after it.
#[test]
fn a_last_heading_is_found_after_the_words_before_it() {
    let page = "#set page(width: 10cm, height: 10cm)\n#outline()\n#pagebreak()\n";
    for (before, page_of) in [("Words before it.\n#pagebreak()\n", 2), ("", 1)] {
        let main = format!("{page}{before}= Last");
        let folder = Folder::new("last-heading", &[("main.typ", &main)]);
        let mut compiler = open(&folder);
        compiler.compile(&HashSet::new());
        let found = compiler.jump_from_cursor("main.typ", main.len());
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].page, page_of, "{found:?}");
    }
}

/// Issue #215: a reference to a heading or an equation that has no number
/// has none to say, so the document gets a rule for them.
#[test]
fn references_to_things_without_numbers_are_drawn() {
    let written = "= Tides _and_ winds <tides>\n\nSee @tides and @sum.\n\n$ 1 + 1 $ <sum>\n";
    let mut doc = quoin_source::Document::open(written, quoin_source::Config::default());
    for kind in ["heading", "equation"] {
        let patch = doc.ready_references(kind).unwrap();
        doc.apply_locked(&patch).unwrap();
    }
    let folder = Folder::new("plain-references", &[("main.typ", written)]);
    let mut compiler = open(&folder);
    let bare = compiler.compile(&HashSet::new()).diagnostics;
    assert_eq!(bare.len(), 2, "{bare:?}");
    assert!(bare.iter().all(|d| d.message.contains("has no number")));
    compiler.set_source("main.typ", doc.source()).unwrap();
    let out = compiler.compile(&HashSet::new());
    assert!(out.pages.is_some(), "{:?}", out.diagnostics);
    // The cursor after one is where the words before it end (#213).
    let at = doc.source().find("@tides").unwrap() + "@tides".len();
    assert_eq!(compiler.jump_from_cursor("main.typ", at - 3), []);
    let near = compiler.jump_near_cursor("main.typ", at - 3);
    let see = compiler.jump_from_cursor("main.typ", at - "See @tides".len());
    assert_eq!((near.len(), see.len()), (1, 1));
    assert!(near[0].y == see[0].y && near[0].x > see[0].x, "{near:?}");
    let html = compiler
        .export(&quoin_compile::ExportFormat::Html)
        .unwrap()
        .remove(0);
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("winds</a> and"), "{html}");
    // Two headings joined into one can leave it with a reference to itself.
    let round = doc.source().replace("winds <", "winds as in @tides <");
    compiler.set_source("main.typ", &round).unwrap();
    let out = compiler.compile(&HashSet::new());
    assert!(out.pages.is_some(), "{:?}", out.diagnostics);
}

/// Typst says so again at every place that asks for the font (#312).
#[test]
fn a_missing_font_is_said_once() {
    let written = "#set text(font: (\"Nowhere UI\", \"Libertinus Serif\"))\n= One\n#text(font: \"Nowhere UI\")[Two]\n#text(font: \"Elsewhere\")[Three]\n";
    let folder = Folder::new("missing-font", &[("main.typ", written)]);
    let mut compiler = open(&folder);
    let said: Vec<String> = compiler
        .compile(&HashSet::new())
        .diagnostics
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        said,
        [
            "The font Nowhere UI is not on this computer, so another stands in.",
            "The font Elsewhere is not on this computer, so another stands in."
        ]
    );
}

/// Every new Word document asks for these two (#558).
#[test]
fn the_missing_fonts_of_a_family_are_said_together() {
    let written = "#set text(font: \"Aptos\")\n#show heading: set text(font: \"Aptos Display\")\n= One\nTwo #text(font: \"Aptos Mono\")[Three]\n#text(font: \"Elsewhere\")[Four]\n";
    let folder = Folder::new("missing-family", &[("main.typ", written)]);
    let mut compiler = open(&folder);
    let said = compiler.compile(&HashSet::new()).diagnostics;
    let words: Vec<&str> = said.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        words,
        [
            "The fonts Aptos, Aptos Display and Aptos Mono are not on this computer, so another stands in.",
            "The font Elsewhere is not on this computer, so another stands in."
        ]
    );
    assert_eq!(said[0].fix, Some(Fix::Aptos));
    assert!(said[0].hints[0].contains("Microsoft"), "{:?}", said[0]);
    assert!(said[1].fix.is_none() && said[1].hints.is_empty());
}

/// A document from somebody else may hold a link. One to a private place
/// would put what is there on the pages, and in a PDF that is sent back.
#[cfg(unix)]
#[test]
fn a_link_to_something_private_is_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    // As a home folder is, whatever the name of the temporary one.
    let home = tmp.path().join("home");
    let root = home.join("doc");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/id"), "secret").unwrap();
    fs::write(home.join(".token"), "secret").unwrap();
    fs::write(home.join("shared.txt"), "shared").unwrap();
    fs::write(root.join(".notes"), "own").unwrap();
    let link = |to: &str, name: &str| std::os::unix::fs::symlink(to, root.join(name)).unwrap();
    link("../.ssh/id", "key.txt");
    link("../.ssh", "folder");
    link("../.token", "token.txt");
    link("/dev/zero", "endless.txt");
    link("/proc/self/environ", "program.txt");
    link("../shared.txt", "shared.txt");
    link(".notes", "own.txt");
    let read = |file: &str| {
        fs::write(root.join("main.typ"), format!("#read(\"{file}\")")).unwrap();
        let mut compiler = Compiler::open(&Location::find(&root).unwrap()).unwrap();
        compiler.compile(&HashSet::new())
    };
    for file in ["key.txt", "folder/id", "token.txt", "endless.txt"] {
        let out = read(file);
        assert!(out.pages.is_none(), "{file}");
        let said = &out.diagnostics[0].message;
        assert!(said.contains("private"), "{said}");
    }
    // Nor for the settings, which are read before anything else.
    link("/dev/zero", "quoin.toml");
    assert_eq!(
        quoin_compile::Settings::read(&root).unwrap(),
        Default::default()
    );
    if cfg!(target_os = "linux") {
        let out = read("program.txt");
        assert!(out.diagnostics[0].message.contains("private"));
    }
    for file in ["shared.txt", "own.txt", ".notes"] {
        let out = read(file);
        assert!(out.pages.is_some(), "{file}: {:?}", out.diagnostics);
    }
}

/// Pages that took so long that newer ones came first are not taken for the
/// document's.
#[test]
fn late_pages_do_not_replace_newer_ones() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("main.typ"), "one").unwrap();
    let mut compiler = Compiler::open(&Location::find(tmp.path()).unwrap()).unwrap();
    let old = compiler.start();
    compiler
        .set_source("main.typ", "one\n#pagebreak()\ntwo")
        .unwrap();
    assert_eq!(compiler.compile(&HashSet::new()).pages.unwrap().len(), 2);
    let (pages, current) = compiler.keep(old.finish(&HashSet::new()));
    assert_eq!((pages.pages.unwrap().len(), current), (1, false));
    let there = compiler.jump_from_cursor("main.typ", 18);
    assert_eq!(there.first().map(|at| at.page), Some(1));
}

#[test]
fn the_cursor_is_found_after_a_save() {
    let folder = Folder::new("saved-cursor", &[("main.typ", "= Tides\n\nSea.\n")]);
    let mut compiler = open(&folder);
    compiler.compile(&HashSet::new());
    let found = |compiler: &Compiler, text: &str| {
        let at = |words: &str| text.find(words).unwrap() + 2;
        ["Tides", "Sea"].map(|w| compiler.jump_from_cursor("main.typ", at(w)).len())
    };
    // The first letters typed, and more after them, then what is on disk.
    let text = "= Tides\n\nThe tide.\n\nThe Sea is in.\n";
    for typed in ["= Tides\n\nT\n\nSea.\n", text] {
        compiler.set_source("main.typ", typed).unwrap();
        // What is above it is where it was, before the pages are set again.
        assert_eq!(found(&compiler, typed)[0], 1);
        compiler.compile(&HashSet::new());
    }
    fs::write(folder.path().join("main.typ"), text).unwrap();
    compiler.saved_source("main.typ", text);
    assert!(compiler.all_unsaved().is_empty());
    assert_eq!(found(&compiler, text), [1, 1]);
    // Something else writes the file.
    fs::write(folder.path().join("main.typ"), "Other.").unwrap();
    compiler.refresh();
    assert_eq!(compiler.source("main.typ").as_deref(), Some("Other."));
}
