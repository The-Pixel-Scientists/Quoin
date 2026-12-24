// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io::Write;

use serde_json::json;
use tempfile::TempDir;

use super::*;

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 40 20"><rect width="WIDE" height="10" fill="#257de0"/></svg>"##;

/// A project as Tally saves it: how many answered, by sex.
fn figures(run: &str, women: &str, wide: &str) -> Value {
    json!({
        "format": "tally-figures", "version": 1, "engine": "0.1.0", "name": "Clinic survey 2026",
        "saved_at": "2026-12-24T10:00:00Z",
        "results": {
            "a1b2c3d4e5f6": {
                "title": "Frequencies",
                "sentences": {"Finding": format!("{women} of those who answered were women.")},
                "tables": {"Q1. Sex": {
                    "title": "Q1. Sex", "rows": ["Women", "Men"], "columns": [null, "Per cent"],
                    "cells": {"Women": {"Per cent": women}, "Men": {"Per cent": "38%"}},
                    "print": [["", "Per cent"], ["Women", women], ["Men", "38%"]], "notes": ["Weighted."],
                }},
                "charts": {"Sex": {
                    "title": "Sex", "headline": "More women than men", "source": "Clinic survey",
                    "description": format!("Women {women}, men 38%."), "svg": SVG.replace("WIDE", wide),
                }},
                "mark": format!("mark {women}"), "out_of_date": null,
                "made": {"analysis": "frequencies", "choices": {"vars": ["sex"]}, "reading": {}, "at": run,
                    "in_words": "weighted by wt", "data": format!("data {run}")},
            },
            "ffffffffffff": {
                "title": "Means", "sentences": {}, "tables": {}, "charts": {}, "mark": "m", "out_of_date": null,
                "made": {"at": "2026-12-24T09:00:00Z", "in_words": "", "choices": {}, "data": null},
            },
        },
    })
}

struct Desk {
    dir: TempDir,
    tally: Tally,
}

const ID: &str = "a1b2c3d4e5f6";

impl Desk {
    /// A document beside a saved project.
    fn new() -> Self {
        let desk = Self {
            dir: tempfile::tempdir().unwrap(),
            tally: Tally::default(),
        };
        fs::create_dir(desk.root()).unwrap();
        desk.write("Words.\n");
        desk.save(&figures("2026-12-24T09:00:00Z", "62%", "10"));
        desk
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("Report")
    }

    fn project(&self) -> PathBuf {
        self.dir.path().join("Clinic.tally")
    }

    fn write(&self, main: &str) {
        fs::write(self.root().join("main.typ"), main).unwrap();
    }

    fn save(&self, figures: &Value) {
        let mut zip = zip::ZipWriter::new(fs::File::create(self.project()).unwrap());
        let how = zip::write::SimpleFileOptions::default();
        zip.start_file("project.json", how).unwrap();
        zip.write_all(b"{}").unwrap();
        zip.start_file(MEMBER, how).unwrap();
        zip.write_all(figures.to_string().as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn choose(&self) -> Project {
        choose(&self.tally, &self.root(), &self.project(), None, None).unwrap()
    }

    /// The document with a number, a table and a chart of the first
    /// analysis, and what each edit wrote.
    fn with_figures(&self) -> Open {
        let file = self.choose().file;
        let pictures = bring(&self.tally, &self.root(), &file, ID, None).unwrap();
        crate::data::add_library(&self.root(), false).unwrap();
        self.write(&page(&pictures["Sex"]));
        Open::for_test(&self.root())
    }

    fn accept(&self, stamp: &str) -> Result<Written, String> {
        let chosen = Accepted {
            file: FILE.into(),
            ids: vec![ID.into()],
            stamp: stamp.into(),
        };
        accept(&self.tally, &self.root(), &[chosen])
    }

    fn news(&self, open: &mut Open) -> News {
        news(&self.tally, &self.root(), &uses(open)).remove(0)
    }
}

const FILE: &str = "tally/clinic-survey-2026.json";

fn page(picture: &str) -> String {
    let at = |rest: &str| format!("(\"results\", \"{ID}\", {rest})");
    format!(
        "#import \"/quoin-data.typ\": data-value, data-table, data-chart\n\nOf the patients, #data-value(\"/{FILE}\", {}) were women this year.\n\n#figure(\n  data-table(\"/{FILE}\", at: {}),\n  caption: [Sex],\n)\n\n#figure(\n  image(\"/{picture}\", alt: data-value(\"/{FILE}\", {})),\n  caption: [Sex],\n)\n",
        at("\"tables\", \"Q1. Sex\", \"cells\", \"Women\", \"Per cent\""),
        at("\"tables\", \"Q1. Sex\", \"print\""),
        at("\"charts\", \"Sex\", \"description\""),
    )
}

#[test]
fn an_analysis_is_listed_shown_and_taken_once() {
    let desk = Desk::new();
    let project = desk.choose();
    assert_eq!(
        (project.file.as_str(), project.name.as_str(), project.found),
        (FILE, "Clinic survey 2026", true)
    );
    let titles: Vec<_> = project.results.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Frequencies", "Means"]);
    assert_eq!(project.results[0].about, "Q1. Sex");
    assert!(!project.results[0].taken);
    // Looking takes nothing.
    assert!(!desk.root().join("tally").exists());
    assert_eq!(projects(&desk.tally, &desk.root()).len(), 1);

    let all = shown(&desk.tally, &desk.root(), FILE, ID).unwrap();
    let table = &all.tables[0];
    assert_eq!(table.headings, ["", "Per cent"]);
    let named: Vec<_> = table.rows[0].cells.iter().map(|c| c.named).collect();
    assert_eq!(named, [false, true]);
    assert_eq!(table.rows[1].name.as_deref(), Some("Men"));
    assert!(all.charts[0].svg.is_some());
    assert_eq!(all.listed.made.how, "weighted by wt");

    let pictures = bring(&desk.tally, &desk.root(), FILE, ID, None).unwrap();
    assert_eq!(pictures["Sex"], "tally/clinic-survey-2026-a1b2c3-sex.svg");
    assert!(desk.root().join(&pictures["Sex"]).is_file());
    let kept = read_own(&desk.root(), FILE).unwrap();
    // Only what is used, with when it was saved and by what.
    assert_eq!(kept.results.keys().collect::<Vec<_>>(), [ID]);
    assert_eq!(text(&kept.results[ID], "engine"), "0.1.0");
    assert!(kept.results[ID]["charts"]["Sex"].get("svg").is_none());
    assert_eq!(
        text(&kept.results[ID]["made"], "data"),
        "data 2026-12-24T09:00:00Z"
    );
    let links = fs::read_to_string(desk.root().join(LINKS)).unwrap();
    assert!(links.contains("\"../Clinic.tally\""), "{links}");

    // An analysis has one version in a document: taking another table from
    // it brings no newer numbers in beside the old.
    desk.save(&figures("2026-12-25T09:00:00Z", "65%", "20"));
    let again = desk.choose();
    assert_eq!(again.file, FILE);
    assert!(again.results[0].taken && again.results[0].newer);
    bring(&desk.tally, &desk.root(), FILE, ID, None).unwrap();
    let all = shown(&desk.tally, &desk.root(), FILE, ID).unwrap();
    assert_eq!(all.tables[0].rows[0].cells[1].text, "62%");
    assert!(all.listed.newer);
}

#[test]
fn newer_figures_wait_to_be_taken_and_can_go_back() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    let compiled = open.compiler.compile(&Default::default());
    assert!(
        compiled.diagnostics.is_empty(),
        "{:?}",
        compiled.diagnostics
    );
    assert_eq!(desk.news(&mut open).results, []);

    desk.save(&figures("2026-12-25T09:00:00Z", "65%", "20"));
    let news = desk.news(&mut open);
    let newer = &news.results[0];
    assert!(newer.data && !newer.choices);
    let kinds: Vec<_> = newer.changes.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Kind::Number, Kind::Table, Kind::Chart]);
    let number = &newer.changes[0];
    assert_eq!(
        (number.before.as_str(), number.after.as_deref()),
        ("62%", Some("65%"))
    );
    assert_eq!(number.name, "Women: Per cent");
    assert_eq!(number.around.0, "Of the patients, ");
    assert_eq!(number.around.1, " were women this year.");
    let source = fs::read_to_string(desk.root().join("main.typ")).unwrap();
    assert!(source[number.place.from..number.place.to].starts_with("data-value("));
    assert_eq!(newer.changes[1].cells, Some(1));

    // Nothing has moved yet.
    let read = |file: &str| fs::read_to_string(desk.root().join(file)).unwrap();
    assert!(read(FILE).contains("62%") && !read(FILE).contains("65%"));
    let done = desk.accept(&news.stamp).unwrap();
    assert!(read(FILE).contains("65%"));
    assert!(read("tally/clinic-survey-2026-a1b2c3-sex.svg").contains("width=\"20\""));
    assert_eq!(desk.news(&mut open).results, []);

    desk.tally.before.lock().unwrap().insert(desk.root(), done);
    // While a file is not as Quoin left it, nothing goes back.
    let (picture, aside) = (
        desk.root().join("tally/clinic-survey-2026-a1b2c3-sex.svg"),
        desk.root().join("aside.svg"),
    );
    let held = |desk: &Desk| desk.tally.before.lock().unwrap().contains_key(&desk.root());
    fs::rename(&picture, &aside).unwrap();
    fs::create_dir(&picture).unwrap();
    assert!(put_back(&desk.tally, &desk.root()).is_err());
    // Then it can be tried again.
    assert!(held(&desk));
    fs::remove_dir(&picture).unwrap();
    fs::rename(&aside, &picture).unwrap();
    put_back(&desk.tally, &desk.root()).unwrap();
    assert!(!held(&desk));
    assert!(read(FILE).contains("62%"));
    assert!(read("tally/clinic-survey-2026-a1b2c3-sex.svg").contains("width=\"10\""));
    assert!(put_back(&desk.tally, &desk.root()).is_err());
}

#[test]
fn what_was_not_shown_is_not_taken() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    desk.save(&figures("2026-12-25T09:00:00Z", "65%", "20"));
    let stamp = desk.news(&mut open).stamp;
    desk.save(&figures("2026-12-26T09:00:00Z", "70%", "20"));
    let why = desk.accept(&stamp).unwrap_err();
    assert!(why.contains("saved in Tally again"), "{why}");
}

#[test]
fn a_figure_tally_has_no_more_is_said_and_never_guessed() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    let mut now = figures("2026-12-25T09:00:00Z", "65%", "20");
    let one = &mut now["results"][ID];
    one["tables"]["Q1. Sex"]["cells"] = json!({"Men": {"Per cent": "100%"}});
    one["charts"] = json!({});
    desk.save(&now);
    let news = desk.news(&mut open);
    let after: Vec<_> = news.results[0]
        .changes
        .iter()
        .map(|c| c.after.is_some())
        .collect();
    assert_eq!(after, [false, true, false]);

    // The writer may take it all the same. Then the page says what is
    // missing rather than printing something else.
    desk.accept(&news.stamp).unwrap();
    assert!(
        !desk
            .root()
            .join("tally/clinic-survey-2026-a1b2c3-sex.svg")
            .exists()
    );
    open.compiler.refresh();
    let said = open.compiler.compile(&Default::default()).diagnostics;
    assert!(
        said.iter()
            .any(|d| d.message.contains("\"Women\" is not in")),
        "{said:?}"
    );

    // When Tally has it again, that is news as well.
    desk.save(&figures("2026-12-26T09:00:00Z", "66%", "30"));
    let news = desk.news(&mut open);
    let back: Vec<_> = news.results[0]
        .changes
        .iter()
        .map(|c| (c.kind, c.name.as_str(), c.back, c.after.as_deref()))
        .collect();
    assert_eq!(
        back[0],
        (Kind::Number, "Women: Per cent", true, Some("66%"))
    );
    assert_eq!((back[1].0, back[1].2), (Kind::Table, false));
    assert_eq!(
        (back[2].0, back[2].1, back[2].2),
        (Kind::Chart, "Sex", true)
    );
    desk.accept(&news.stamp).unwrap();
    open.compiler.refresh();
    let said = open.compiler.compile(&Default::default()).diagnostics;
    assert!(said.is_empty(), "{said:?}");

    // One taken out of the Report altogether leaves the document's own.
    now["results"].as_object_mut().unwrap().remove(ID);
    desk.save(&now);
    let newer = desk.news(&mut open).results;
    assert!(newer[0].after.is_none());
}

#[test]
fn an_analysis_run_again_with_the_same_answer_changes_nothing_on_the_page() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    desk.save(&figures("2026-12-25T09:00:00Z", "62%", "10"));
    let news = desk.news(&mut open);
    assert_eq!(news.results[0].changes, []);
    assert_eq!(
        news.results[0].after.as_ref().unwrap().at,
        "2026-12-25T09:00:00Z"
    );
}

#[test]
fn a_figure_is_found_again_after_more_writing() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    desk.save(&figures("2026-12-25T09:00:00Z", "65%", "20"));
    let change = desk.news(&mut open).results[0].changes[0].clone();
    let was = fs::read_to_string(desk.root().join("main.typ")).unwrap();
    let words = "A new first paragraph.\n\n";
    let head = was.find("Of the").unwrap();
    desk.write(&format!("{}{words}{}", &was[..head], &was[head..]));
    let now = uses(&mut Open::for_test(&desk.root()));
    let found = now.iter().find(|u| u.figure == change.figure).unwrap();
    assert_eq!(found.place.from, change.place.from + words.len());
}

#[test]
fn a_chart_with_words_the_writer_typed_is_followed_by_its_picture() {
    let desk = Desk::new();
    drop(desk.with_figures());
    desk.write("#image(\"tally/clinic-survey-2026-a1b2c3-sex.svg\", alt: \"Mine\")\n");
    let mut open = Open::for_test(&desk.root());
    desk.save(&figures("2026-12-25T09:00:00Z", "62%", "30"));
    let news = desk.news(&mut open);
    assert_eq!(news.results[0].changes.len(), 1);
    assert_eq!(news.results[0].changes[0].kind, Kind::Chart);
}

#[test]
fn a_moved_project_is_found_by_what_is_in_it() {
    let desk = Desk::new();
    let mut open = desk.with_figures();
    let moved = desk.dir.path().join("Clinic, final.tally");
    fs::rename(desk.project(), &moved).unwrap();
    assert!(!desk.news(&mut open).found);
    // The document still has its figures.
    assert!(projects(&desk.tally, &desk.root())[0].results[0].taken);
    let choose = |file| choose(&desk.tally, &desk.root(), &moved, file, None);
    assert_eq!(choose(None).unwrap().file, FILE);
    assert!(desk.news(&mut open).found);

    // Another project altogether is refused in its place.
    let mut other = figures("2026-12-25T09:00:00Z", "1%", "1");
    other["results"] = json!({"999999999999": other["results"][ID]});
    let path = desk.dir.path().join("Other.json");
    fs::write(&path, other.to_string()).unwrap();
    let refuse = super::choose(&desk.tally, &desk.root(), &path, Some(FILE), None);
    assert!(refuse.unwrap_err().contains("None of the analyses"));
    // Chosen for itself, it has its own file though its name is the same.
    let own = super::choose(&desk.tally, &desk.root(), &path, None, None).unwrap();
    assert_eq!(own.file, "tally/clinic-survey-2026-2.json");
}

#[test]
fn the_way_to_a_project_stays_on_this_drive() {
    let desk = Desk::new();
    let root = desk.root();
    let here = fs::canonicalize(desk.dir.path()).unwrap();
    assert_eq!(way_to(&root, &desk.project()).unwrap(), "../Clinic.tally");
    let deep = root.join("a/b");
    fs::create_dir_all(&deep).unwrap();
    assert_eq!(way_to(&deep, &desk.project()), None);
    assert_eq!(
        follow(&root, "../Clinic.tally"),
        Some(here.join("Clinic.tally"))
    );
    assert_eq!(
        follow(&root, "a/b.JSON"),
        Some(here.join("Report/a/b.JSON"))
    );
    for way in [
        "",
        "/etc/x.tally",
        "//server/share/x.tally",
        "\\\\server\\share\\x.tally",
        "..\\x.tally",
        "C:/x.tally",
        "../x.tally:other",
        "../../../../../../../../../../../x.tally",
        "../secret.txt",
    ] {
        assert_eq!(follow(&root, way), None, "{way}");
    }
}

#[test]
fn projects_quoin_cannot_use_say_why() {
    let desk = Desk::new();
    let path = desk.dir.path().join("x.json");
    let why = |value: Value| {
        fs::write(&path, value.to_string()).unwrap();
        read_project(&path).unwrap_err()
    };
    assert!(why(json!({"rows": []})).contains("no figures from Tally"));
    let mut newer = figures("", "1%", "1");
    newer["version"] = json!(2);
    assert!(why(newer).contains("Update Quoin"));
    let mut failed = figures("", "1%", "1");
    failed["problem"] = json!("The disk is full.");
    failed["results"] = json!({});
    assert!(why(failed).contains("The disk is full."));

    let mut zip = zip::ZipWriter::new(fs::File::create(desk.project()).unwrap());
    zip.start_file("project.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert!(
        read_project(&desk.project())
            .unwrap_err()
            .contains("save it again")
    );
    fs::write(desk.project(), "not a zip").unwrap();
    assert!(
        read_project(&desk.project())
            .unwrap_err()
            .contains("damaged")
    );
}

#[test]
fn only_drawings_are_taken_as_pictures() {
    let svg = |inside: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1" height="1">{inside}</svg>"#
        )
    };
    for good in [
        "<text>on time = 4, url(x) and javascript</text>",
        "<use href=\"#a\"/>",
        "<rect fill=\"url(#a)\" clip-path=\"url('#b')\"/>",
        "<image href=\"data:image/png;base64,AA==\"/>",
    ] {
        assert!(is_drawing(&svg(good)), "{good}");
    }
    for bad in [
        "<script>1</script>",
        "<rect onload=\"x()\"/>",
        "<image xlink:href=\"https://example.com/a.png\"/>",
        "<image href=\"file:///etc/passwd\"/>",
        "<a href=\"javascript:x()\"><text>a</text></a>",
        "<rect style=\"fill: url(https://example.com/a)\"/>",
        "<style>@import 'a.css';</style>",
        "<foreignObject/>",
    ] {
        assert!(!is_drawing(&svg(bad)), "{bad}");
    }
    assert!(!is_drawing("<html/>"));
    assert!(!is_drawing(
        "<!DOCTYPE svg [<!ENTITY a \"b\">]><svg xmlns=\"http://www.w3.org/2000/svg\"/>"
    ));
}

#[test]
fn names_of_files_are_plain() {
    assert_eq!(slug("Âge & sex (Q1), 2026", 40), "age-sex-q1-2026");
    assert_eq!(slug("…", 40), "");
    assert_eq!(slug("a long name", 6), "a-long");
}
