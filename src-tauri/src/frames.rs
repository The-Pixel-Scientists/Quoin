// SPDX-License-Identifier: AGPL-3.0-or-later

//! Frames on the page, between the compiler and the source mapper (issue
//! #34). The compiler knows where each frame landed and which words it
//! holds; the mapper knows which call in the source that is, and how to
//! change it. This joins the two, and finds a place in the source for a new
//! frame, so that it lands on the page the person drew it on.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

use quoin_compile::check::Finding;
use quoin_compile::frames::DrawnFrame;
use quoin_compile::page_pictures::{PagePicture, lift};
use quoin_compile::{Compiled, Compiler, Contents, ContentsLine, Finished, Numbered};
use quoin_source::{BlockKind, Counted, Document, FRAMES_FILE, FRAMES_TYPST, Geometry, Holds};
use serde::{Deserialize, Serialize};
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, Open, write_atomic};
use crate::editor::{EditorDoc, View, describe};

/// What marks a [`FRAMES_FILE`] as Quoin's own.
const OURS: &str = "// Quoin frames, version ";

/// Places in the source tried for a new frame before giving up.
const MOST_TRIES: usize = 6;

/// A frame on a page and its call in the source.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedFrame {
    #[serde(flatten)]
    pub drawn: DrawnFrame,
    /// The call's byte range in the frame's file.
    pub from: usize,
    pub to: usize,
    /// False when code sets the frame's place, so it cannot be dragged.
    pub movable: bool,
    /// Whether it holds nothing, so that a picture can go in (#189).
    pub empty: bool,
    /// The picture that fills it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<FramePicture>,
    /// False when the bar cannot change its line, or its corners, without
    /// losing some of what the source says.
    pub plain_line: bool,
    pub plain_corners: bool,
}

/// A picture that fits its frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FramePicture {
    /// From the document's folder.
    pub path: String,
    pub alt: String,
    /// It covers the whole frame, and loses what falls outside.
    pub crop: bool,
}

/// The pages, and the frames on them.
#[derive(Debug, Clone, Serialize)]
pub struct Drawn {
    #[serde(flatten)]
    pub compiled: Compiled,
    /// The pictures that the pages name, but for those the caller has.
    pub pictures: Vec<PagePicture>,
    /// The document changed while its pages were being set.
    pub behind: bool,
    /// Missing when the pages are, or are behind, so the interface keeps the
    /// last ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<Vec<PlacedFrame>>,
    /// What to put right for people who cannot see the pages (#188).
    /// Missing in the same cases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub findings: Option<Vec<Finding>>,
    /// The numbers they print. Missing in the same cases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printed: Option<Printed>,
}

/// The numbers on the pages, as the writing shows them.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Printed {
    /// What each cross-reference prints, such as "Table 1", by how it is
    /// written: `days`, `days[Tab.]` with a word of its own, or
    /// `days(page)` for its page.
    pub references: BTreeMap<String, String>,
    /// What stands beside the headings, captions and equations of each file.
    pub beside: BTreeMap<String, Numbers>,
    /// What each table of contents of a file lists, by how many times
    /// `#outline(` is written before it there. Empty for one that is not
    /// drawn, or has nothing to list.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub contents: Lists,
    /// The same for the sources a file lists, by its `#bibliography(`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: Lists,
}

/// For each file, the lines of each list in it.
type Lists = BTreeMap<String, Vec<Vec<Line>>>;

/// A line of a table of contents, or a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub level: usize,
    /// What stands before the words, such as `1.1` or `Figure 2`.
    pub number: String,
    pub words: String,
    pub page: String,
}

/// The lines of each table of contents or, if `sources`, of each list of
/// them, for [`Printed`].
fn listed(compiler: &Compiler, drawn: &[Contents], sources: bool) -> Lists {
    let call = if sources {
        "#bibliography("
    } else {
        "#outline("
    };
    let mut all = Lists::new();
    for one in drawn.iter().filter(|one| one.sources == sources) {
        let text = compiler.source(&one.file).unwrap_or_default();
        // One in the middle of some code is not a block of the writing.
        let Some(before) = one.at.checked_sub(1).and_then(|at| text.get(..at)) else {
            continue;
        };
        if !text[before.len()..].starts_with(call) {
            continue;
        }
        let nth = before.matches(call).count();
        let lists = all.entry(one.file.clone()).or_default();
        lists.resize(lists.len().max(nth + 1), Vec::new());
        if lists[nth].is_empty() {
            let line = |l: &ContentsLine| Line {
                level: l.level,
                number: l.number.clone(),
                words: l.words.clone(),
                page: l.page.clone(),
            };
            lists[nth] = one.lines.iter().map(line).collect();
        }
    }
    all
}

/// What stands before each heading and each caption of a file, and at the
/// side of each display equation, in the order
/// of [`quoin_source::Counted`]. Empty where nothing does.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Numbers {
    pub headings: Vec<String>,
    pub figures: Vec<String>,
    pub equations: Vec<String>,
}

/// The numbers of the last compile.
fn printed(compiler: &Compiler, editors: &HashMap<String, EditorDoc>) -> Printed {
    let drawn = compiler.printed();
    let mut places: HashMap<String, Counted> = HashMap::new();
    let mut beside: BTreeMap<String, Numbers> = BTreeMap::new();
    for one in drawn.beside {
        let Some(text) = compiler.source(&one.file) else {
            continue;
        };
        let counted =
            places
                .entry(one.file.clone())
                .or_insert_with(|| match editors.get(&one.file) {
                    Some(open) if open.source() == text => open.document().counted(),
                    _ => Document::open(text, Default::default()).counted(),
                });
        let numbers = beside.entry(one.file).or_insert_with(|| Numbers {
            headings: vec![String::new(); counted.headings.len()],
            figures: vec![String::new(); counted.figures.len()],
            equations: vec![String::new(); counted.equations.len()],
        });
        let (all, words) = match one.kind {
            Numbered::Heading => (&counted.headings, &mut numbers.headings),
            Numbered::Figure => (&counted.figures, &mut numbers.figures),
            Numbered::Equation => (&counted.equations, &mut numbers.equations),
        };
        // The first, where a loop or a file read twice draws it again.
        if let Ok(which) = all.binary_search(&one.at)
            && words[which].is_empty()
        {
            words[which] = one.words;
        }
    }
    Printed {
        references: drawn.references,
        beside,
        contents: listed(compiler, &drawn.contents, false),
        sources: listed(compiler, &drawn.contents, true),
    }
}

/// The frames of the last compile with their calls. `source` gives the text
/// a file was compiled from. A frame drawn more than once, such as by a
/// loop, is listed each time but cannot be moved.
pub fn placed(compiler: &Compiler, editors: &HashMap<String, EditorDoc>) -> Vec<PlacedFrame> {
    let drawn = compiler.frames();
    let mut calls = HashMap::new();
    for frame in &drawn {
        if calls.contains_key(&frame.file) {
            continue;
        }
        let Some(text) = compiler.source(&frame.file) else {
            continue;
        };
        let found = match editors.get(&frame.file) {
            Some(open) if open.source() == text => open.document().frames(),
            _ => Document::open(text, Default::default()).frames(),
        };
        calls.insert(frame.file.clone(), found);
    }
    let mut out: Vec<PlacedFrame> = drawn
        .into_iter()
        .filter_map(|drawn| {
            let call = calls
                .get(&drawn.file)?
                .iter()
                .find(|c| c.range.contains(&drawn.offset))?;
            Some(PlacedFrame {
                from: call.range.start,
                to: call.range.end,
                movable: call.movable,
                empty: call.holds == Holds::Nothing,
                picture: match &call.holds {
                    // One written by hand may be from the file's own folder.
                    Holds::Picture(p) => {
                        compiler
                            .path_beside(&drawn.file, &p.path)
                            .map(|path| FramePicture {
                                path,
                                alt: p.alt.clone(),
                                crop: p.crop,
                            })
                    }
                    _ => None,
                },
                plain_line: call.plain_line,
                plain_corners: call.plain_corners,
                drawn,
            })
        })
        .collect();
    let mut times: HashMap<(String, usize), usize> = HashMap::new();
    for f in &out {
        *times.entry((f.drawn.file.clone(), f.from)).or_default() += 1;
    }
    for f in &mut out {
        f.movable &= times[&(f.drawn.file.clone(), f.from)] == 1;
    }
    out
}

/// Puts Quoin's frames file in the document, or replaces an older version
/// of it. Answers whether it wrote one.
fn bring_file(root: &Path) -> Result<bool, String> {
    let path = root.join(FRAMES_FILE);
    match quoin_compile::read_text(root, FRAMES_FILE) {
        Ok(text) if text == FRAMES_TYPST => Ok(false),
        Ok(text) if !text.contains(OURS) => Err(format!(
            "This document has a {FRAMES_FILE} that is not Quoin's. Rename it, then add the frame again."
        )),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!(
            "{FRAMES_FILE} cannot be read: {}",
            crate::words::words(e)
        )),
        _ => {
            crate::words::there(root).map_err(crate::words::words)?;
            write_atomic(&path, FRAMES_TYPST.as_bytes()).map_err(crate::words::words)?;
            Ok(true)
        }
    }
}

/// Brings the open document's frames file up to date, for a frame that is
/// new or uses what an older version did not have.
pub(crate) fn bring(open: &mut Open) -> Result<(), String> {
    if bring_file(&open.location.root)? {
        open.note_own_write(
            &open.location.root.join(FRAMES_FILE),
            FRAMES_TYPST.as_bytes(),
        );
        open.compiler.refresh();
    }
    Ok(())
}

/// Blocks after which a frame's call would fall on `page`, likeliest first.
fn anchors(doc: &Document, compiler: &Compiler, path: &str, page: usize) -> Vec<Option<usize>> {
    let blocks = doc.blocks();
    let page_of = |at: usize| compiler.jump_from_cursor(path, at).first().map(|p| p.page);
    let mut best = Vec::new();
    let mut fair = Vec::new();
    // Beside a frame already on that page, so the new one is drawn over it.
    for frame in placed(compiler, &HashMap::new()).iter().rev() {
        if frame.drawn.page == page && frame.drawn.file == path {
            best.extend(
                blocks
                    .iter()
                    .position(|b| b.range == (frame.from..frame.to))
                    .map(Some),
            );
        }
    }
    let frames = doc.frames();
    for i in paragraph_ends(doc) {
        let b = &blocks[i];
        if frames.iter().any(|f| f.range.start == b.range.start) {
            continue;
        }
        let Some(first) = page_of(b.range.start + 1) else {
            continue;
        };
        if first > page {
            break;
        }
        let last = page_of(b.range.end - 1).unwrap_or(first);
        if last == page {
            fair.push(Some(i));
        }
    }
    // The last ones on the page keep the frame's words, which a screen
    // reader meets in this order, after the page's own.
    fair.reverse();
    best.truncate(1);
    best.extend(fair);
    best.truncate(MOST_TRIES - 2);
    best.push(blocks.len().checked_sub(1));
    // The top of the page's text, for a page with one long paragraph.
    let set_up = blocks
        .iter()
        .take_while(|b| {
            matches!(
                b.kind,
                BlockKind::Locked | BlockKind::Break | BlockKind::Comment
            )
        })
        .count();
    best.push(set_up.checked_sub(1));
    best
}

/// Puts a frame at `at` on `page` of the file `path`, open in the visual
/// editor: the one whose call is `moved`, or a new empty one. Each place it
/// might go in the source is compiled to see that it does land on that page.
pub(crate) fn add_frame(
    open: &mut Open,
    path: &str,
    page: usize,
    at: Geometry,
    moved: Option<Range<usize>>,
) -> Result<View, String> {
    bring(open)?;
    let editor = open
        .editors
        .get(path)
        .ok_or("The visual editor is not open on that file.")?;
    let import = if path.contains('/') {
        format!("/{FRAMES_FILE}")
    } else {
        FRAMES_FILE.to_string()
    };
    let before = editor.document().clone();
    // A frame that moves is taken out first, turned and sized as asked.
    let mut doc = before.clone();
    let call = match moved {
        Some(call) => {
            let patch = doc.set_frame(call.clone(), at).map_err(describe)?;
            let call = call.start..call.end - patch.range.len() + patch.text.len();
            doc.apply(&patch).map_err(describe)?;
            let text = doc.source()[call.clone()].to_string();
            let patch = doc.cut_frame(call).map_err(describe)?;
            doc.apply(&patch).map_err(describe)?;
            open.compiler
                .set_source(path, doc.source())
                .map_err(|e| e.to_string())?;
            open.compiler.lay_out();
            Some(text)
        }
        None => None,
    };
    let mut tried = Trial {
        compiler: &mut open.compiler,
        doc: &doc,
        path,
        import: &import,
        at,
        call: call.as_deref(),
    };
    let mut found = anchors(&doc, tried.compiler, path, page)
        .into_iter()
        .find(|&after| tried.lands(after) == Some(page));
    if found.is_none() {
        // Words made by code have no place in the source to look up, so
        // look by halves for where in the file the page is.
        let ends = paragraph_ends(&doc);
        let at = ends.partition_point(|&i| tried.lands(Some(i)).is_none_or(|p| p < page));
        found = ends
            .get(at)
            .map(|&i| Some(i))
            .filter(|&after| tried.lands(after) == Some(page));
    }
    if let Some((after, at)) = found.and_then(|after| tried.write(after))
        && let Some(editor) = open.editors.get_mut(path)
    {
        let view = editor.add_frame(&before.patch_to(after.source()), at)?;
        open.compiler
            .set_source(path, &view.source)
            .map_err(|e| e.to_string())?;
        return Ok(view);
    }
    open.compiler
        .set_source(path, before.source())
        .map_err(|e| e.to_string())?;
    open.compiler.lay_out();
    Err("No paragraph in this file ends on that page, so a frame has nowhere to go in the text. End a paragraph there first.".into())
}

/// A new frame, tried in one place after another.
struct Trial<'a> {
    compiler: &'a mut Compiler,
    doc: &'a Document,
    path: &'a str,
    import: &'a str,
    at: Geometry,
    /// The source of a frame that moves here from another page.
    call: Option<&'a str>,
}

impl Trial<'_> {
    /// The document with the frame written after `after`, and its call.
    fn write(&self, after: Option<usize>) -> Option<(Document, Range<usize>)> {
        let (patch, call) = match self.call {
            Some(call) => self.doc.put_frame(after, call),
            None => self.doc.insert_frame(after, self.at, self.import),
        }
        .ok()?;
        let mut doc = self.doc.clone();
        doc.apply(&patch).ok()?;
        Some((doc, call))
    }

    /// The page the frame falls on when it is written after `after`.
    fn lands(&mut self, after: Option<usize>) -> Option<usize> {
        let (doc, call) = self.write(after)?;
        self.compiler.set_source(self.path, doc.source()).ok()?;
        self.compiler.lay_out().then_some(())?;
        self.compiler
            .frames()
            .iter()
            .find(|f| f.file == self.path && call.contains(&f.offset))
            .map(|f| f.page)
    }
}

/// Paragraphs, the places a frame can follow without parting a heading from
/// its text or a list from itself.
fn paragraph_ends(doc: &Document) -> Vec<usize> {
    doc.blocks()
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == BlockKind::Paragraph)
        .map(|(i, _)| i)
        .collect()
}

/// Where the interface asks for a frame: a page (from 0), and points from
/// its top left corner.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Spot {
    page: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Puts a frame at `spot` in the open document: a new empty one, or the one
/// whose call is `moved`, from another page.
#[tauri::command]
pub async fn put_frame<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
    spot: Spot,
    moved: Option<(usize, usize)>,
) -> Result<View, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        crate::document::inside(&open.location.root, &path)?;
        let at = Geometry {
            x: Some(spot.x),
            y: Some(spot.y),
            width: Some(spot.width),
            height: Some(spot.height),
            rotate: None,
        };
        let moved = moved.map(|(from, to)| from..to);
        add_frame(&mut open, &path, spot.page, at, moved)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Compiles, and says where the frames are.
pub(crate) fn draw(open: &mut Open, done: Finished, known: &HashSet<String>) -> Drawn {
    let (mut compiled, current) = open.compiler.keep(done);
    // Where things are written has moved when the text has changed.
    let drew = current && compiled.pages.is_some();
    Drawn {
        pictures: compiled
            .pages
            .as_mut()
            .map(|pages| lift(pages, known))
            .unwrap_or_default(),
        frames: drew.then(|| placed(&open.compiler, &open.editors)),
        findings: drew.then(|| open.compiler.findings()),
        printed: drew.then(|| printed(&open.compiler, &open.editors)),
        behind: !current,
        compiled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Edit, FrameBorder, LayerStep};
    use quoin_compile::ExportFormat;

    const MM: f64 = 72.0 / 25.4;

    /// A document folder open in the visual editor, removed when dropped.
    struct Folder {
        root: std::path::PathBuf,
        open: Open,
    }

    impl Folder {
        fn new(name: &str, main: &str) -> Self {
            let root = std::env::temp_dir() // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
                .join(format!("quoin-frames-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("main.typ"), main).unwrap();
            let mut open = Open::for_test(&root);
            open.editors
                .insert("main.typ".into(), EditorDoc::open(main, None));
            open.compiler.lay_out();
            Self { root, open }
        }

        fn draw(&mut self) -> Vec<PlacedFrame> {
            let known = HashSet::new();
            let done = self.open.compiler.start().finish(&known);
            let drawn = draw(&mut self.open, done, &known);
            assert!(
                drawn.compiled.diagnostics.is_empty(),
                "{:?}",
                drawn.compiled.diagnostics
            );
            drawn.frames.unwrap()
        }

        fn edit(&mut self, edit: Edit) -> View {
            let view = self
                .open
                .editors
                .get_mut("main.typ")
                .unwrap()
                .edit(&edit)
                .unwrap();
            self.open
                .compiler
                .set_source("main.typ", &view.source)
                .unwrap();
            view
        }

        fn add(&mut self, page: usize) -> Result<View, String> {
            add_frame(&mut self.open, "main.typ", page, somewhere(), None)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn somewhere() -> Geometry {
        Geometry {
            x: Some(20.0 * MM),
            y: Some(35.0 * MM),
            width: Some(60.0 * MM),
            height: Some(40.0 * MM),
            rotate: None,
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    const PAGES: &str = "#set page(paper: \"a5\", margin: (x: 2cm, y: 10%))\n\n= One\n\n#lorem(120)\n\nShort end.\n\n#lorem(300)\n\n== Two\n\n#lorem(150) last\n\nThe very end.\n";

    #[test]
    fn a_new_frame_lands_on_the_page_it_was_drawn_on() {
        let mut folder = Folder::new("lands", PAGES);
        let pages = folder.open.compiler.compile(&HashSet::new()).pages.unwrap();
        assert_eq!(pages.len(), 3);
        for page in 0..3 {
            let view = folder.add(page).unwrap_or_else(|e| panic!("{page}: {e}"));
            let (from, to) = view.frame.unwrap();
            assert!(view.source[from..to].starts_with("#frame(x: 20mm, y: 35mm"));
            let frames = folder.draw();
            let frame = frames.iter().find(|f| f.from == from).unwrap();
            assert_eq!((frame.drawn.page, frame.to), (page, to));
            assert!(frame.movable);
            assert!(near(frame.drawn.x, 20.0 * MM) && near(frame.drawn.y, 35.0 * MM));
            assert!(near(frame.drawn.margins.left, 20.0 * MM));
            assert!(near(frame.drawn.margins.top, 21.0 * MM));
            assert!(frame.drawn.line > 10.0 && frame.drawn.line < 16.0);
        }
        assert!(folder.root.join(FRAMES_FILE).is_file());
        // The frames take no room: there are still three pages.
        let pages = folder.open.compiler.compile(&HashSet::new()).pages.unwrap();
        assert_eq!(pages.len(), 3);
        // A second frame on a page is drawn over the first.
        let view = folder.add(1).unwrap();
        let on_page: Vec<_> = folder
            .draw()
            .into_iter()
            .filter(|f| f.drawn.page == 1)
            .collect();
        assert_eq!(on_page.last().unwrap().from, view.frame.unwrap().0);
        assert!(folder.add(7).is_err());
        for _ in 0..4 {
            folder.edit(Edit::Undo);
        }
        assert_eq!(folder.open.editors["main.typ"].source(), PAGES);
    }

    /// Each number goes to what it is printed beside, in the
    /// file that has it, whether that is open or not (#325).
    #[test]
    fn the_numbers_on_the_pages_are_given_file_by_file() {
        let main = "#set heading(numbering: \"1.\")\n= One\n#heading(numbering: none)[Odd]\n\
                    #figure(rect(), caption: [A], numbering: none)\n#figure(rect(), caption: [B])\n\
                    #set math.equation(numbering: \"(1)\")\nLet $x$ be\n$ y $\n\
                    #include \"two.typ\"\nSee @c.\n";
        let mut folder = Folder::new("numbers", main);
        let two =
            "= Two\n#heading(numbering: none, level: 1)[x]\n#figure(rect(), caption: [C]) <c>\n";
        folder.open.compiler.set_source("two.typ", two).unwrap();
        folder.draw();
        let printed = printed(&folder.open.compiler, &folder.open.editors);
        let of = |file: &str| printed.beside[file].clone();
        assert_eq!(of("main.typ").headings, ["1."]);
        assert_eq!(of("main.typ").figures, ["", "Figure 1:"]);
        assert_eq!(of("main.typ").equations, ["(1)"]);
        assert_eq!(of("two.typ").headings, ["2."]);
        assert_eq!(of("two.typ").figures, ["Figure 2:"]);
        assert_eq!(printed.references["c"], "Figure 2");
    }

    #[test]
    fn a_table_of_contents_says_what_it_lists() {
        let main = "#set page(numbering: \"1\")\n// #outline(\n#outline(depth: 1)\n\n\
                    #outline(title: none, target: figure.where(kind: image))\n\n\
                    #set heading(numbering: \"1.\")\n= Where the boats are kept\n== Deeper\n\
                    #figure(rect(), caption: [A boat, *red*])\n#pagebreak()\n= Last\n";
        let mut folder = Folder::new("contents", main);
        folder.draw();
        let printed = printed(&folder.open.compiler, &folder.open.editors);
        let line = |number: &str, words: &str, page: &str| Line {
            level: 1,
            number: number.into(),
            words: words.into(),
            page: page.into(),
        };
        let lists = &printed.contents["main.typ"];
        assert_eq!(lists.len(), 3);
        assert_eq!(lists[0], []);
        let headings = [
            line("1.", "Where the boats are kept", "1"),
            line("2.", "Last", "2"),
        ];
        assert_eq!(lists[1], headings);
        assert_eq!(lists[2], [line("Figure 1", "A boat, red", "1")]);
    }

    #[test]
    fn a_list_of_sources_says_what_is_in_it() {
        for (style, number, words) in [
            (
                "ieee",
                "[1]",
                "A. Smith, _Training at sea_. 2024. [Online]. Available: https://example.org/sea",
            ),
            (
                "apa",
                "",
                "Smith, A. (2024). _Training at sea_. https://example.org/sea",
            ),
        ] {
            let main =
                format!("Trained @smith2024.\n\n#bibliography(\"a.bib\", style: \"{style}\")\n");
            let mut folder = Folder::new(&format!("sources-{style}"), &main);
            let bib = "@book{smith2024,\n  title = {Training at sea},\n  author = {Smith, Ada},\n  year = {2024},\n  url = {https://example.org/sea},\n}\n";
            std::fs::write(folder.root.join("a.bib"), bib).unwrap();
            folder.open.compiler.refresh();
            folder.draw();
            let printed = printed(&folder.open.compiler, &folder.open.editors);
            assert_eq!(printed.contents, Lists::new());
            let one = Line {
                level: 1,
                number: number.into(),
                words: words.replace('_', ""),
                page: String::new(),
            };
            assert_eq!(printed.sources["main.typ"], [[one]]);
        }
    }

    #[test]
    fn a_nearly_empty_document_takes_a_frame() {
        for main in ["", "= Title\n", "#set page(paper: \"a4\")\n"] {
            let mut folder = Folder::new("empty", main);
            let view = folder.add(0).unwrap();
            assert_eq!(folder.draw().len(), 1, "{}", view.source);
        }
    }

    #[test]
    fn a_frame_dragged_to_another_page_takes_its_words_along() {
        let mut folder = Folder::new("pages", PAGES);
        let view = folder.add(0).unwrap();
        let (from, to) = view.frame.unwrap();
        let before = folder.edit(Edit::InsertText {
            at: to - 1,
            text: "Words".into(),
        });
        let place = Geometry {
            x: Some(50.0 * MM),
            ..somewhere()
        };
        folder.open.compiler.lay_out();
        let moved = Some(from..to + "Words".len());
        let view = add_frame(&mut folder.open, "main.typ", 2, place, moved).unwrap();
        let (from, to) = view.frame.unwrap();
        assert_eq!(
            &view.source[from..to],
            "#frame(x: 50mm, y: 35mm, width: 60mm, height: 40mm)[Words]"
        );
        let frames = folder.draw();
        assert_eq!((frames.len(), frames[0].drawn.page), (1, 2));
        // One undo puts it back.
        assert_eq!(folder.edit(Edit::Undo).source, before.source);
    }

    #[test]
    fn moving_turning_and_layering_show_on_the_page() {
        let mut folder = Folder::new("moves", PAGES);
        folder.add(0).unwrap();
        folder.add(0).unwrap();
        let first = folder.draw()[0].clone();
        let view = folder.edit(Edit::SetFrame {
            from: first.from,
            to: first.to,
            x: Some(0.0),
            y: None,
            width: None,
            height: Some(100.0),
            rotate: Some(12.0),
        });
        let moved = folder.draw()[0].clone();
        assert_eq!(view.frame, Some((moved.from, moved.to)));
        assert!(near(moved.drawn.x, 0.0) && near(moved.drawn.y, first.drawn.y));
        assert!((moved.drawn.height - 100.0).abs() < 0.02, "{moved:?}");
        assert!(near(moved.drawn.rotate, 12.0));

        let page = folder.draw().iter().map(|f| (f.from, f.to)).collect();
        let view = folder.edit(Edit::LayerFrame {
            from: moved.from,
            to: moved.to,
            page,
            layer: LayerStep::Front,
        });
        let frames = folder.draw();
        assert!(near(frames[1].drawn.rotate, 12.0));
        assert_eq!(view.frame, Some((frames[1].from, frames[1].to)));

        folder.edit(Edit::DeleteFrame {
            from: frames[1].from,
            to: frames[1].to,
        });
        assert_eq!(folder.draw().len(), 1);
    }

    /// Two pages, with a frame on each and another on the first.
    fn story(name: &str) -> Folder {
        let long: String = (1..=5)
            .map(|n| {
                format!("Part {n} beta gamma delta epsilon zeta eta theta iota kappa lambda. ")
            })
            .collect();
        Folder::new(
            name,
            &format!(
                "#import \"quoin-frames.typ\": frame\n#set page(paper: \"a5\")\n\nFirst.\n\n#frame(x: 10mm, y: 40mm, width: 50mm, height: 30mm)[{}\n\n- One *bold* item\n- Omega closes the text]\n\n#frame(x: 80mm, y: 40mm, width: 50mm, height: 30mm)[]\n\n#pagebreak()\n\nSecond.\n\n#frame(x: 10mm, y: 40mm, width: 50mm, height: 60mm)[]\n",
                long.trim()
            ),
        )
    }

    #[test]
    fn text_runs_on_through_linked_frames() {
        let mut folder = story("runs-on");
        bring(&mut folder.open).unwrap();
        let frames = folder.draw();
        assert!(frames[0].drawn.over && !frames[1].drawn.over);
        let into = |f: &PlacedFrame, to: &PlacedFrame, page: &[PlacedFrame]| Edit::LinkFrame {
            from: f.from,
            to: f.to,
            into: (to.from, to.to),
            page: page.iter().map(|f| (f.from, f.to)).collect(),
        };
        folder.edit(into(&frames[0], &frames[1], &frames[..2]));
        // Too much for two: the last one says so.
        let frames = folder.draw();
        assert!(frames[1].drawn.over);
        let view = folder.edit(into(&frames[1], &frames[2], &frames[..2]));
        let frames = folder.draw();
        assert_eq!(view.frame, Some((frames[2].from, frames[2].to)));
        assert!(frames.iter().all(|f| !f.drawn.over));
        assert!(
            frames
                .iter()
                .all(|f| f.drawn.link.as_deref() == Some("story-1"))
        );
        let pages: Vec<String> = (0..2)
            .map(|p| folder.open.compiler.page_text(p).unwrap())
            .collect();
        assert!(!pages[0].contains("Omega") && pages[1].contains("Omega closes the text"));
        assert_eq!((pages[0].clone() + &pages[1]).matches("theta").count(), 5);

        // Taking the middle one out hands its share to the last.
        folder.edit(Edit::UnlinkFrame {
            from: frames[1].from,
            to: frames[1].to,
            rest: false,
        });
        let frames = folder.draw();
        let links: Vec<bool> = frames.iter().map(|f| f.drawn.link.is_some()).collect();
        assert_eq!(links, [true, false, true]);
        assert!(
            folder
                .open
                .compiler
                .page_text(1)
                .unwrap()
                .contains("Omega closes")
        );
    }

    #[test]
    fn a_click_finds_words_that_were_cut() {
        use quoin_compile::Target;
        let mut folder = story("clicks");
        bring(&mut folder.open).unwrap();
        let f = folder.draw();
        for (a, b) in [(0, 1), (1, 2)] {
            let f = folder.draw();
            folder.edit(Edit::LinkFrame {
                from: f[a].from,
                to: f[a].to,
                into: (f[b].from, f[b].to),
                page: vec![],
            });
        }
        assert_eq!(f.len(), 3);
        folder.draw();
        let source = folder.open.editors["main.typ"].source().to_string();
        // Every word of the paragraph that is cut goes to the page and back.
        let mut found = 0;
        for (at, word) in source.match_indices(['g', 'k']) {
            if !source[at..].starts_with("gamma") && !source[at..].starts_with("kappa") {
                continue;
            }
            let points = folder.open.compiler.jump_from_cursor("main.typ", at + 1);
            let point = points.first().unwrap_or_else(|| panic!("{word} at {at}"));
            let back =
                folder
                    .open
                    .compiler
                    .jump_from_click(point.page, point.x + 2.0, point.y - 2.0);
            let Some(Target::Source { file, offset }) = back else {
                panic!("no source for {word} at {at}");
            };
            assert_eq!(file, "main.typ");
            assert!(offset.abs_diff(at) <= 1, "{at} came back as {offset}");
            found += 1;
        }
        assert_eq!(found, 10);
    }

    #[test]
    fn a_document_from_any_template_takes_frames() {
        for id in ["plain", "report", "article", "letter"] {
            let mut folder = Folder::new(&format!("template-{id}"), "");
            std::fs::remove_dir_all(&folder.root).unwrap();
            crate::starters::create(&folder.root, id, Path::new("/none")).unwrap();
            let main = std::fs::read_to_string(folder.root.join("main.typ")).unwrap();
            // Words on the first page and a few more pages after it.
            let main = format!("{main}\n\n#lorem(500)\n\nA last paragraph.\n");
            folder.open = Open::for_test(&folder.root);
            let editor = EditorDoc::with(&main, folder.open.config());
            folder.open.editors.insert("main.typ".into(), editor);
            folder.open.compiler.set_source("main.typ", &main).unwrap();
            assert!(folder.open.compiler.lay_out(), "{id}");
            let pages = folder.open.compiler.compile(&HashSet::new()).pages.unwrap();
            for page in [0, pages.len() - 1] {
                folder
                    .add(page)
                    .unwrap_or_else(|e| panic!("{id}, page {page}: {e}"));
                let frames = folder.draw();
                let added = frames.iter().rfind(|f| f.drawn.page == page).unwrap();
                assert!(
                    near(added.drawn.x, 20.0 * MM) && near(added.drawn.y, 35.0 * MM),
                    "{id}, page {page}: {added:?}"
                );
                assert!(added.movable);
            }
            assert_eq!(folder.draw().len(), 2, "{id}");
        }
    }

    #[test]
    fn frames_drawn_by_a_loop_or_a_chapter_are_told_apart() {
        let mut folder = Folder::new(
            "loop",
            "#import \"quoin-frames.typ\": frame\n#for i in (10mm, 50mm) [#frame(x: i)[Twice]]\n\n#include \"chapter.typ\"\n",
        );
        std::fs::write(folder.root.join(FRAMES_FILE), FRAMES_TYPST).unwrap();
        std::fs::write(
            folder.root.join("chapter.typ"),
            "#import \"/quoin-frames.typ\": frame\n#frame(x: 5mm, y: 5mm)[In a chapter]\n",
        )
        .unwrap();
        folder.open.compiler.refresh();
        let frames = folder.draw();
        let seen: Vec<_> = frames
            .iter()
            .map(|f| (f.drawn.file.as_str(), f.movable))
            .collect();
        assert_eq!(
            seen,
            [
                ("main.typ", false),
                ("main.typ", false),
                ("chapter.typ", true)
            ]
        );
    }

    #[test]
    fn someone_elses_frames_file_is_left_alone() {
        let mut folder = Folder::new("theirs", "Hello\n");
        let path = folder.root.join(FRAMES_FILE);
        std::fs::write(&path, "#let mine = 1\n").unwrap();
        assert!(folder.add(0).unwrap_err().contains("not Quoin's"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "#let mine = 1\n");
        // An older version of Quoin's own is brought up to date.
        std::fs::write(&path, "// Quoin frames, version 0.\n").unwrap();
        folder.add(0).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), FRAMES_TYPST);
    }

    #[test]
    fn a_shape_and_a_picture_are_drawn_and_a_reader_passes_over_the_shape() {
        let mut folder = Folder::new(
            "looks",
            "#set document(title: \"T\")\n#set text(lang: \"en\")\n= Title\n\nWords.\n",
        );
        std::fs::write(
            folder.root.join("dot.svg"),
            "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='40' height='20' fill='#f00'/></svg>",
        )
        .unwrap();
        folder.add(0).unwrap();
        let frame = folder.draw().remove(0);
        assert!(frame.empty && frame.picture.is_none());
        assert_eq!(frame.drawn.look, Default::default());
        let (from, to) = (frame.from, frame.to);
        let look = Edit::SetFrameLook {
            from,
            to,
            fill: Some("#12263a".into()),
            border: Some(FrameBorder::new("#ff0000", 2.0)),
            radius: Some(3.0 * MM),
            inset: None,
            ellipse: Some(true),
        };
        assert!(look.uses_frames());
        folder.edit(look);
        let shape = folder.draw().remove(0);
        assert_eq!(shape.drawn.look.fill.as_deref(), Some("#12263a"));
        assert_eq!(shape.drawn.look.border.as_deref(), Some("#ff0000"));
        assert!(near(shape.drawn.look.border_width, 2.0));
        assert!(shape.drawn.look.ellipse && !shape.drawn.over);
        // A shape is decoration: accessible PDF asks for no words for it.
        let strict = ExportFormat::Pdf {
            standard: Some(quoin_compile::PdfKind::Ua1),
        };
        folder.open.compiler.export(&strict).unwrap();
        let html = folder.open.compiler.export(&ExportFormat::Html).unwrap();
        let html = String::from_utf8(html[0].clone()).unwrap();
        assert!(html.contains("Words.") && !html.contains("<div"), "{html}");

        let fill = |alt: &str| Edit::FillFrame {
            from: shape.from,
            to: shape.to,
            path: "dot.svg".into(),
            alt: alt.into(),
            crop: false,
        };
        // Version 2 of the frames file would say it does not fit.
        assert!(fill("").uses_frames());
        folder.edit(fill(""));
        let filled = folder.draw().remove(0);
        assert!(!filled.empty && !filled.drawn.over);
        assert_eq!(filled.picture.unwrap().path, "dot.svg");
        // A picture is not decoration, so its missing words are found.
        assert!(folder.open.compiler.export(&strict).is_err());
        folder.edit(Edit::Undo);
        folder.edit(fill("A red dot"));
        folder.open.compiler.export(&strict).unwrap();
        // One undo for each change, back to the empty frame.
        folder.edit(Edit::Undo);
        folder.edit(Edit::Undo);
        let plain = folder.draw().remove(0);
        assert_eq!((plain.from, plain.to), (from, to));
        assert_eq!(plain.drawn.look, Default::default());
    }

    #[test]
    fn a_picture_in_a_chapters_own_folder_is_named_from_the_top() {
        let mut folder = Folder::new("beside", "#include \"chapters/one.typ\"\n");
        let chapters = folder.root.join("chapters");
        std::fs::create_dir_all(&chapters).unwrap();
        for file in ["quoin-frames.typ", "chapters/quay.svg", "top.svg"] {
            let text = match file {
                FRAMES_FILE => FRAMES_TYPST,
                _ => "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'/>",
            };
            std::fs::write(folder.root.join(file), text).unwrap();
        }
        let frame = |path| format!("#frame[#image(\"{path}\", width: 100%, height: 100%)]\n\n");
        let text: String = ["quay.svg", "../top.svg", "/top.svg"].map(frame).concat();
        std::fs::write(
            chapters.join("one.typ"),
            format!("#import \"/quoin-frames.typ\": frame\n\n{text}"),
        )
        .unwrap();
        folder.open.compiler.refresh();
        let paths: Vec<_> = folder
            .draw()
            .into_iter()
            .map(|f| f.picture.unwrap().path)
            .collect();
        assert_eq!(paths, ["chapters/quay.svg", "top.svg", "top.svg"]);
    }

    #[test]
    fn linked_words_reach_every_export_once() {
        let mut folder = story("exports");
        let text = folder.open.editors["main.typ"]
            .source()
            .replace("#frame(", "#frame(link: \"story-1\", ");
        let text = format!("#set document(title: \"T\")\n{text}");
        bring(&mut folder.open).unwrap();
        folder.open.compiler.set_source("main.typ", &text).unwrap();
        assert!(folder.draw().iter().all(|f| f.drawn.link.is_some()));
        let html = folder.open.compiler.export(&ExportFormat::Html).unwrap();
        let html = String::from_utf8(html[0].clone()).unwrap();
        assert_eq!(html.matches("Omega closes the text").count(), 1);
        for standard in [quoin_compile::PdfKind::Ua1, quoin_compile::PdfKind::A2b] {
            folder
                .open
                .compiler
                .export(&ExportFormat::Pdf {
                    standard: Some(standard),
                })
                .unwrap_or_else(|e| panic!("{e:?}"));
        }
    }

    #[test]
    fn a_frames_words_reach_a_tagged_pdf_and_a_web_page() {
        let mut folder = Folder::new(
            "export",
            "#set document(title: \"T\")\n#set text(lang: \"en\")\n= Title\n\nWords before.\n",
        );
        let view = folder.add(0).unwrap();
        let at = view.frame.unwrap().1 - 1;
        folder.edit(Edit::InsertText {
            at,
            text: "Framed words".into(),
        });
        assert!(folder.open.compiler.lay_out());
        let text = folder.open.compiler.page_text(0).unwrap();
        assert!(text.contains("Framed words"), "{text}");
        let html = folder.open.compiler.export(&ExportFormat::Html).unwrap();
        let html = String::from_utf8(html[0].clone()).unwrap();
        assert!(html.contains("Framed words"), "{html}");
        for standard in [quoin_compile::PdfKind::Ua1, quoin_compile::PdfKind::A2b] {
            folder
                .open
                .compiler
                .export(&ExportFormat::Pdf {
                    standard: Some(standard),
                })
                .unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
}
