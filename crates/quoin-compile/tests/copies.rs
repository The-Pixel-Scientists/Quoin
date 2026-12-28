//! A copy of the document for each row of a data file.

use std::fs;

use quoin_compile::copies::rows;
use quoin_compile::data::{DATA_FILE, DATA_LIBRARY, with_each};
use quoin_compile::{Compiler, ExportFormat, Location};

const PEOPLE: &str = "name,street,due\nAnn Jones,1 High Street,\"£1,200\"\nBo Li,,£40\n";
const LETTER: &str = "#import \"/quoin-data.typ\": data-value, data-each\n\
    #set page(width: 300pt, height: 200pt, numbering: \"1\")\n\
    = Dear #data-each(\"/people.csv\", \"name\")\n\n\
    #data-each(\"/people.csv\", \"street\") You owe #data-each(\"/people.csv\", \"due\"). See @end.\n\n\
    #pagebreak()\n\n#set heading(numbering: \"1\")\n== The end <end>\n";

fn letter(library: &str) -> (tempfile::TempDir, Compiler) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.typ"), LETTER).unwrap();
    fs::write(dir.path().join("people.csv"), PEOPLE).unwrap();
    fs::write(dir.path().join(DATA_FILE), library).unwrap();
    let compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    (dir, compiler)
}

fn page(c: &mut Compiler) -> String {
    let compiled = c.compile(&Default::default());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );
    c.page_text(0).unwrap()
}

#[test]
fn the_pages_show_the_first_row_until_another_is_asked_for() {
    let (_dir, mut c) = letter(DATA_LIBRARY);
    let first = page(&mut c);
    assert!(first.contains("Dear Ann Jones"), "{first}");
    assert!(first.contains("£1,200"), "{first}");
    c.show_row(2);
    let second = page(&mut c);
    assert!(second.contains("Dear Bo Li"), "{second}");
    // An empty cell leaves nothing, and stops nothing.
    assert!(second.contains("You owe £40"), "{second}");
    c.show_row(3);
    let past = c.compile(&Default::default());
    assert!(
        past.diagnostics[0]
            .message
            .contains("people.csv has no row 3. It has 2"),
        "{:?}",
        past.diagnostics
    );
}

#[test]
fn a_document_from_before_copies_takes_the_function_and_keeps_its_own() {
    let from = DATA_LIBRARY.find("// Copies ---").unwrap();
    let old = &DATA_LIBRARY[..from];
    let now = with_each(old).unwrap();
    assert!(now.starts_with(old.trim_end()));
    assert_eq!(with_each(&now), None);
    let (_dir, mut c) = letter(&now);
    assert!(page(&mut c).contains("Dear Ann Jones"));

    // One with copies takes only what came after them.
    let from = DATA_LIBRARY.find("// Empty lines ---").unwrap();
    let mine = DATA_LIBRARY[..from].replace("has no row ", "is short of ");
    let now = with_each(&mine).unwrap();
    assert!(now.contains("is short of ") && now.contains("#let data-lines("));
    assert_eq!(now.matches("#let data-each(").count(), 1);
    assert_eq!(with_each(DATA_LIBRARY), None);
}

#[test]
fn a_line_with_only_empty_cells_on_it_leaves_no_gap() {
    // #451.
    let (dir, _) = letter(DATA_LIBRARY);
    let words = |body: &str| {
        let text = format!(
            "#import \"/quoin-data.typ\": data-each, data-lines\n#show par: data-lines\n\
             #let name = data-each(\"/people.csv\", \"name\")\n\
             #let street = data-each(\"/people.csv\", \"street\")\n{body}\n"
        );
        fs::write(dir.path().join("main.typ"), text).unwrap();
        let mut c = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
        c.show_row(2);
        let page = c.export(&ExportFormat::Html).unwrap().remove(0);
        let page = String::from_utf8(page).unwrap();
        let (_, main) = page.split_once("<main>").unwrap();
        let main = main.split_once("</main>").unwrap().0;
        main.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(words("#name \\ #street \\ York"), "<p>Bo Li<br>York</p>");
    assert_eq!(words("#name \\ *#street* \\ York"), "<p>Bo Li<br>York</p>");
    assert_eq!(words("#name \\ York \\ #street"), "<p>Bo Li<br>York</p>");
    // On lines or in paragraphs, and what somebody left empty stays so.
    assert_eq!(
        words("#name\n\n#street\n\nYork"),
        "<p>Bo Li</p> <p>York</p>"
    );
    assert_eq!(words("#name \\ \\ York"), "<p>Bo Li<br><br>York</p>");
    assert_eq!(words("#name \\ #street, York"), "<p>Bo Li<br>, York</p>");
}

#[test]
fn copies_are_a_pdf_each_or_one_to_print() {
    let (_dir, mut c) = letter(DATA_LIBRARY);
    let one = c.copy_pdf(2).unwrap();
    let alone = c.export(&ExportFormat::Pdf { standard: None }).unwrap();
    let has = |pdf: &[u8], what: &str| {
        pdf.windows(what.len())
            .filter(|w| *w == what.as_bytes())
            .count()
    };
    assert_eq!(
        has(&one, "/StructTreeRoot"),
        has(&alone[0], "/StructTreeRoot")
    );
    assert_ne!(one, alone[0]);

    let all = c.copies_pdf(2, None).unwrap();
    assert_eq!(has(&all, "/Type /Page\n") + has(&all, "/Type/Page/"), 4);
    assert_eq!(has(&all, "/StructTreeRoot"), 0);
    let (row, why) = c.copies_pdf(3, None).unwrap_err();
    assert_eq!(row, 3);
    assert!(why[0].message.contains("no row 3"), "{why:?}");
}

#[test]
fn every_row_is_read_as_it_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(200);
    let put = |file: &str, text: &str| fs::write(dir.path().join(file), text).unwrap();
    put(
        "a.csv",
        &format!("name\n{}", format!("{long}\n").repeat(600)),
    );
    let (columns, all) = rows(dir.path(), "a.csv", &[]).unwrap();
    assert_eq!((columns, all.len()), (vec!["name".to_string()], 600));
    assert_eq!(all[599][0], long);

    put("a.json", r#"{"staff": [{"people": [{"name": "Ann"}]}]}"#);
    let at = |path: &[&str]| path.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let found = rows(dir.path(), "a.json", &at(&["staff", "1", "people"])).unwrap();
    assert_eq!(found.1, [["Ann"]]);
    assert!(rows(dir.path(), "a.json", &at(&["staff", "2"])).is_err());
    assert!(rows(dir.path(), "none.csv", &[]).is_err());
}

#[test]
fn a_name_that_is_also_a_word_for_nothing_is_a_name() {
    let (dir, _) = letter(DATA_LIBRARY);
    fs::write(
        dir.path().join("people.csv"),
        "name,street,due\nNa,-,£1\nNull, ,£2\n",
    )
    .unwrap();
    let mut c = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let first = page(&mut c);
    assert!(first.contains("Dear Na"), "{first}");
    assert!(first.contains("- You owe"), "{first}");
    c.show_row(2);
    let second = page(&mut c);
    assert!(second.contains("Dear Null"), "{second}");
    assert_eq!(c.shown_row(), 2);
}

#[test]
fn a_file_outside_the_folder_is_never_read() {
    let above = tempfile::tempdir().unwrap();
    fs::write(above.path().join("people.csv"), PEOPLE).unwrap();
    let root = above.path().join("doc");
    fs::create_dir(&root).unwrap();
    let whole = above.path().join("people.csv");
    for file in [
        "../people.csv",
        "a/../../people.csv",
        whole.to_str().unwrap(),
    ] {
        let why = rows(&root, file, &[]).unwrap_err();
        assert!(why.contains("is not in the document’s folder"), "{why}");
    }
}
