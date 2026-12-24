// SPDX-License-Identifier: AGPL-3.0-or-later
//! Headers and footers, as Typst. Word sets them out by hand, with tabs,
//! tables, and pictures at places on the page, so this keeps where things
//! are, where the import of a document keeps only what they are.
//!
//! What is written is code, not markup, and every word from the file is in
//! a string, so nothing in it can be read as Typst.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use roxmltree::{Document, Node};

use super::faces::{Face, Faces, Rule, Side, Theme, points, rule};
use crate::docx::package::{Package, Relation};
use crate::docx::runs::{instruction, symbol};
use crate::notes::{Kind, Notes};
use crate::pictures::{MAX_PICTURE_BYTES, Pictures};
use crate::typst::{number, string};
use crate::xml::{attr, child, elements, is_on};

/// Tables in boxes in tables, nested deeper than this, are left out.
const MAX_DEPTH: usize = 8;

/// The page, in points.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sheet {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) top: f64,
    pub(super) right: f64,
    pub(super) bottom: f64,
    pub(super) left: f64,
}

/// A header or a footer.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Edge {
    /// What is in it from top to bottom, as Typst code.
    pub(super) flow: Vec<String>,
    /// What stands at a place on the page.
    pub(super) fixed: Vec<String>,
    /// Whether the page number is in it.
    pub(super) numbers: bool,
}

/// What the file's fields need `lib.typ` to work out.
#[derive(Debug, Default)]
pub(super) struct Uses {
    pub(super) number: bool,
    pub(super) total: bool,
    /// Whether it shows the heading the page is under.
    pub(super) section: bool,
}

pub(super) struct Edges<'a> {
    pub(super) package: &'a mut Package,
    pub(super) pictures: &'a mut Pictures,
    pub(super) notes: &'a mut Notes,
    pub(super) theme: &'a Theme,
    pub(super) faces: &'a Faces,
    pub(super) sheet: Sheet,
    pub(super) uses: Uses,
    /// Of the part being read.
    pub(super) relations: HashMap<String, Relation>,
    fixed: Vec<String>,
    numbers: bool,
    /// Something to see has been found.
    any: bool,
    /// It is the document's own first lines that are read, whose words are
    /// not kept.
    opening: bool,
    depth: usize,
}

enum Item {
    /// Words, and how they look where that is not as the paragraph does.
    Words(String, String),
    Code(String),
    /// A picture or shape in the line.
    Drawing(String),
}

/// What is between two tabs.
struct Part {
    side: Side,
    items: Vec<Item>,
    number: bool,
}

struct Field {
    instruction: String,
    face: Face,
    /// Its words are written by Typst, so the ones Word kept are not.
    replaced: bool,
    showing: bool,
}

/// A paragraph as it is read.
struct Line {
    face: Face,
    parts: Vec<Part>,
    fields: Vec<Field>,
    placed: Vec<String>,
    /// How far down the placed things that words go round or under reach.
    reach: f64,
    tabs: usize,
}

impl Line {
    fn items(&mut self) -> &mut Vec<Item> {
        if self.parts.is_empty() {
            self.parts.push(Part {
                side: Side::Left,
                items: Vec::new(),
                number: false,
            });
        }
        let last = self.parts.len() - 1;
        &mut self.parts[last].items
    }

    fn quiet(&self) -> bool {
        self.fields.iter().any(|f| !f.showing || f.replaced)
    }

    /// Goes on past a tab.
    fn tab(&mut self, side: Option<Side>) {
        let stops = self.face.tabs.iter().filter_map(|(_, side)| *side);
        let side = side.or_else(|| stops.clone().nth(self.tabs));
        self.tabs += 1;
        self.items();
        match side {
            Some(side) if side != Side::Left => self.parts.push(Part {
                side,
                items: Vec::new(),
                number: false,
            }),
            _ => self.items().push(Item::Code("h(2em)".into())),
        }
    }
}

fn pt(n: f64) -> String {
    format!("{}pt", number(n))
}

fn colour(c: &str) -> String {
    format!("rgb({})", string(&format!("#{c}")))
}

fn stroke(r: &Rule) -> String {
    format!("{} + {}", pt(r.width), colour(&r.colour))
}

/// Lines of code, each further in than the braces round them.
pub(super) fn braced(lines: &[String]) -> String {
    let inside = lines.join("\n").replace('\n', "\n  ");
    format!("{{\n  {inside}\n}}")
}

/// `face` as arguments of `text`, where it differs from `under`.
pub(super) fn text_arguments(faces: &Faces, face: &Face, under: &Face) -> String {
    let mut out = Vec::new();
    if let Some(font) = &face.font
        && face.font != under.font
    {
        out.push(format!("font: {}", faces.stack(font)));
    }
    if let Some(size) = face.size
        && face.size != under.size
    {
        out.push(format!("size: {}", pt(size)));
    }
    let on = |v: Option<bool>| v == Some(true);
    if on(face.bold) != on(under.bold) {
        let weight = if on(face.bold) { "bold" } else { "regular" };
        out.push(format!("weight: \"{weight}\""));
    }
    if on(face.italic) != on(under.italic) {
        let style = if on(face.italic) { "italic" } else { "normal" };
        out.push(format!("style: \"{style}\""));
    }
    if let Some(c) = &face.colour
        && face.colour != under.colour
    {
        out.push(format!("fill: {}", colour(c)));
    }
    out.join(", ")
}

/// A length of a drawing, which are 12,700 to the point.
fn emu(node: Node, name: &str) -> Option<f64> {
    let n: f64 = attr(node, name)?.parse().ok()?;
    Some(n / 12_700.0).filter(|p| p.abs() < 5000.0)
}

fn find<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.descendants().find(|n| n.tag_name().name() == name)
}

impl<'a> Edges<'a> {
    pub(super) fn new(
        package: &'a mut Package,
        pictures: &'a mut Pictures,
        notes: &'a mut Notes,
        (theme, faces): (&'a Theme, &'a Faces),
        sheet: Sheet,
    ) -> Self {
        Self {
            package,
            pictures,
            notes,
            theme,
            faces,
            sheet,
            uses: Uses::default(),
            relations: HashMap::new(),
            fixed: Vec::new(),
            numbers: false,
            any: false,
            opening: false,
            depth: 0,
        }
    }

    /// The header or footer in the part `name`; `None` when nothing in it
    /// can be seen.
    pub(super) fn edge(&mut self, name: &str) -> Option<Edge> {
        let text = self.package.part(name)?;
        let tree = Document::parse(&text).ok()?;
        self.relations = self.package.relations(name);
        (self.any, self.numbers) = (false, false);
        let flow = self.story(tree.root_element());
        let fixed = std::mem::take(&mut self.fixed);
        self.any.then_some(Edge {
            flow,
            fixed,
            numbers: self.numbers,
        })
    }

    /// What a document has at the top of its first page, before its first
    /// words or beside them: a logo often stands there and not in the header.
    pub(super) fn start(&mut self, body: Node) -> Edge {
        let mut flow = Vec::new();
        self.opening = true;
        for p in elements(body).take_while(|n| n.tag_name().name() == "p") {
            let words = p.descendants().any(|n| {
                n.tag_name().name() == "t"
                    && n.text().is_some_and(|t| !t.trim().is_empty())
                    && !n.ancestors().any(|a| a.tag_name().name() == "txbxContent")
            });
            if find(p, "drawing").is_some() {
                let line = self.line(p);
                // A plain box in the line is for the words, such as one for each
                // card on a sheet of them.
                let look = |code: &String| code.contains("image(") || code.contains("place(");
                flow.extend(self.drawings(line, words).filter(look));
            }
            if words {
                break;
            }
        }
        self.opening = false;
        Edge {
            flow,
            fixed: std::mem::take(&mut self.fixed),
            numbers: false,
        }
    }

    fn story(&mut self, node: Node) -> Vec<String> {
        if self.depth >= MAX_DEPTH {
            return Vec::new();
        }
        self.depth += 1;
        let mut out = Vec::new();
        for n in elements(node) {
            match n.tag_name().name() {
                "p" => out.push(self.paragraph(n)),
                "tbl" => out.extend(self.table(n)),
                "sdt" => out.extend(
                    child(n, "sdtContent")
                        .map(|c| self.story(c))
                        .into_iter()
                        .flatten(),
                ),
                "ins" | "customXml" | "smartTag" => out.extend(self.story(n)),
                _ => {}
            }
        }
        self.depth -= 1;
        out
    }

    fn paragraph(&mut self, node: Node) -> String {
        let line = self.line(node);
        self.written(line)
    }

    /// The drawings of a line alone, where it has any that are not at a place
    /// on the page. The writing that comes next starts below them: it cannot
    /// go round.
    fn drawings(&mut self, mut line: Line, words: bool) -> Option<String> {
        for part in &mut line.parts {
            part.items.retain(|i| matches!(i, Item::Drawing(_)));
        }
        line.parts.retain(|p| !p.items.is_empty());
        if line.parts.is_empty() && line.placed.is_empty() {
            return None;
        }
        if words {
            // These are the look of the words, which stay behind.
            line.face.fill = None;
            (line.face.over_line, line.face.under_line) = (None, None);
        }
        if !line.parts.is_empty() {
            return Some(self.written(line));
        }
        // One that takes much of the page is what the page is for, such as a
        // card, and would leave no room to write.
        let most = self.sheet.height / 3.0;
        let reach = Some(line.reach).filter(|r| *r < most).unwrap_or(0.0);
        // An empty line is as high as one with words.
        let own = line.face.size.filter(|_| !words).unwrap_or(0.0) * 1.2;
        Some(format!(
            "block(width: 100%, height: {}, above: 0pt, below: 0pt, {})",
            pt(reach.max(own)),
            braced(&line.placed)
        ))
    }

    fn line(&mut self, node: Node) -> Line {
        let settings = child(node, "pPr");
        let style = settings
            .and_then(|s| child(s, "pStyle"))
            .and_then(|s| attr(s, "val"))
            .and_then(|id| self.faces.id(id))
            .unwrap_or(&self.faces.normal);
        let mut face = Face::read(None, settings, self.theme).over(style);
        // A frame, as Word puts a page number in.
        let frame = settings.and_then(|s| child(s, "framePr"));
        if let Some(side) = frame.and_then(|f| attr(f, "xAlign")) {
            face.side = match side {
                "right" | "outside" => Some(Side::Right),
                "center" => Some(Side::Centre),
                _ => face.side,
            };
        }
        let mut line = Line {
            face,
            parts: Vec::new(),
            fields: Vec::new(),
            placed: Vec::new(),
            reach: 0.0,
            tabs: 0,
        };
        self.runs(node, &mut line, 0);
        line
    }

    /// A paragraph as a block.
    fn written(&mut self, line: Line) -> String {
        let Line {
            face,
            parts,
            placed,
            ..
        } = line;
        let size = face.size.unwrap_or(11.0);
        let mut settings = vec![
            "width: 100%".to_string(),
            format!("above: {}", pt(face.before.unwrap_or(0.0))),
            format!("below: {}", pt(face.after.unwrap_or(0.0))),
        ];
        if let Some(c) = face.fill.as_ref().filter(|c| *c != "ffffff") {
            settings.push(format!("fill: {}", colour(c)));
            self.any = true;
        }
        let lines: Vec<(&str, &Rule)> = [("top", &face.over_line), ("bottom", &face.under_line)]
            .into_iter()
            .filter_map(|(side, r)| Some((side, r.as_ref()?)))
            .collect();
        if !lines.is_empty() {
            let each = |what: &dyn Fn(&Rule) -> String| {
                let all: Vec<String> = lines
                    .iter()
                    .map(|(s, r)| format!("{s}: {}", what(r)))
                    .collect();
                format!("({})", all.join(", "))
            };
            settings.push(format!("stroke: {}", each(&stroke)));
            settings.push(format!("inset: {}", each(&|r| pt(r.space))));
            self.any = true;
        }

        let mut inside = placed;
        let blank = parts.iter().all(|p| p.items.is_empty());
        if blank {
            // An empty line is as high as one with words.
            settings.push(format!("height: {}", pt(size * 1.2)));
        }
        let set = text_arguments(self.faces, &face, &self.faces.normal);
        if !set.is_empty() && !blank {
            inside.push(format!("set text({set})"));
        }
        let side = |s: Side| match s {
            Side::Centre => "center",
            Side::Right => "right",
            Side::Left | Side::Both => "left",
        };
        // The first tab may do no more than bring the words to a side.
        let group = |s: Side| -> String {
            let of: Vec<String> = parts
                .iter()
                .filter(|p| p.side == s && !p.items.is_empty())
                .map(written_part)
                .collect();
            of.join("\n")
        };
        let own = face.side.filter(|s| *s != Side::Both).unwrap_or(Side::Left);
        if parts.iter().any(|p| p.side != Side::Left) {
            let (left, centre, right) =
                (group(Side::Left), group(Side::Centre), group(Side::Right));
            let cell = |code: String| {
                if code.is_empty() {
                    "none".to_string()
                } else {
                    braced(&[code])
                }
            };
            let grid = if centre.is_empty() {
                format!(
                    "grid(\n  columns: (1fr, auto),\n  align: (left + bottom, right + bottom),\n  {},\n  {},\n)",
                    cell(left).replace('\n', "\n  "),
                    cell(right).replace('\n', "\n  ")
                )
            } else {
                format!(
                    "grid(\n  columns: (1fr, auto, 1fr),\n  align: (left + bottom, center + bottom, right + bottom),\n  {},\n  {},\n  {},\n)",
                    cell(left).replace('\n', "\n  "),
                    cell(centre).replace('\n', "\n  "),
                    cell(right).replace('\n', "\n  ")
                )
            };
            inside.push(grid);
        } else if !blank {
            if own != Side::Left {
                inside.push(format!("set align({})", side(own)));
            }
            inside.push(group(Side::Left));
        }
        let block = if inside.is_empty() {
            format!("block({})", settings.join(", "))
        } else {
            format!("block({}, {})", settings.join(", "), braced(&inside))
        };
        let (left, right) = (face.left.unwrap_or(0.0), face.right.unwrap_or(0.0));
        if left.abs() > 0.5 || right.abs() > 0.5 {
            format!("pad(left: {}, right: {}, {block})", pt(left), pt(right))
        } else {
            block
        }
    }

    fn runs(&mut self, node: Node, line: &mut Line, depth: usize) {
        if depth > 40 {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "r" => self.run(n, line),
                "hyperlink" | "ins" | "smartTag" | "customXml" | "dir" | "bdo" => {
                    self.runs(n, line, depth + 1);
                }
                "fldSimple" => {
                    let face = line.face.clone();
                    line.fields.push(Field {
                        instruction: attr(n, "instr").unwrap_or_default().to_string(),
                        face,
                        replaced: false,
                        showing: false,
                    });
                    // How its first words look is how all of it does.
                    if let Some(run) = child(n, "r") {
                        line.fields.last_mut().expect("just put there").face = self.face(run, line);
                    }
                    self.field_shows(line);
                    self.runs(n, line, depth + 1);
                    line.fields.pop();
                }
                "sdt" => {
                    let bound = child(n, "sdtPr")
                        .and_then(|p| child(p, "dataBinding"))
                        .and_then(|b| attr(b, "xpath"))
                        .unwrap_or_default();
                    let content = child(n, "sdtContent");
                    if bound.contains("coreProperties") && bound.contains(":title") {
                        let face = content
                            .and_then(|c| child(c, "r"))
                            .map_or_else(|| line.face.clone(), |r| self.face(r, line));
                        self.code(line, &face, "called");
                    } else if let Some(content) = content {
                        self.runs(content, line, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    fn face(&self, run: Node, line: &Line) -> Face {
        let settings = child(run, "rPr");
        let own = Face::read(settings, None, self.theme);
        let style = settings
            .and_then(|s| child(s, "rStyle"))
            .and_then(|s| attr(s, "val"))
            .and_then(|id| self.faces.id(id));
        match style {
            Some(style) => own.over(style).over(&line.face),
            None => own.over(&line.face),
        }
    }

    /// Something that Typst works out, looking as `face` does.
    fn code(&mut self, line: &mut Line, face: &Face, code: &str) {
        let look = text_arguments(self.faces, face, &line.face);
        let code = if look.is_empty() {
            code.to_string()
        } else {
            format!("text({look}, {code})")
        };
        line.items().push(Item::Code(code));
        self.any = true;
    }

    /// Writes what a field stands for, where Typst can work it out.
    fn field_shows(&mut self, line: &mut Line) {
        let Some(field) = line.fields.last_mut() else {
            return;
        };
        if field.showing {
            return;
        }
        field.showing = true;
        let words = instruction(&field.instruction);
        let name = words.first().map(|w| w.to_ascii_uppercase());
        let code = match name.as_deref() {
            Some("PAGE") => {
                self.uses.number = true;
                self.numbers = true;
                "number"
            }
            Some("NUMPAGES" | "SECTIONPAGES") => {
                self.uses.total = true;
                "total"
            }
            Some("TITLE") => "called",
            Some("STYLEREF") => {
                let style = words.get(1).map(|w| w.to_lowercase()).unwrap_or_default();
                if style == "title" {
                    "called"
                } else if style == "1" || style == "heading 1" {
                    self.uses.section = true;
                    "section"
                } else {
                    return self.kept("headings");
                }
            }
            Some("DATE" | "TIME" | "CREATEDATE" | "SAVEDATE" | "PRINTDATE") => {
                return self.kept("dates");
            }
            Some("AUTHOR" | "USERNAME" | "USERINITIALS" | "USERADDRESS" | "LASTSAVEDBY") => {
                return self.kept("names");
            }
            Some("FILENAME") => return self.kept("file names"),
            // These hold words that do not change.
            Some(
                "HYPERLINK" | "SYMBOL" | "QUOTE" | "EQ" | "ADVANCE" | "INCLUDEPICTURE"
                | "MACROBUTTON" | "GOTOBUTTON" | "FORMTEXT" | "FORMCHECKBOX" | "FORMDROPDOWN",
            )
            | None => return,
            Some(_) => return self.kept("other values"),
        };
        field.replaced = true;
        let face = field.face.clone();
        if line
            .fields
            .iter()
            .rev()
            .skip(1)
            .any(|f| f.replaced || !f.showing)
        {
            return;
        }
        self.code(line, &face, code);
        if code == "number"
            && let Some(part) = line.parts.last_mut()
        {
            part.number = true;
        }
    }

    /// Notes that what a field showed when the file was saved stays.
    fn kept(&mut self, what: &str) {
        // The first words of the document are not in the template at all, but
        // those in a box beside them are.
        if !self.opening || self.depth > 0 {
            self.notes.add(Kind::Fields, what);
        }
    }

    fn run(&mut self, node: Node, line: &mut Line) {
        let face = self.face(node, line);
        if face.hidden == Some(true) {
            return;
        }
        for n in elements(node) {
            self.run_part(n, line, &face, 0);
        }
    }

    fn words(&mut self, line: &mut Line, face: &Face, text: &str) {
        if text.is_empty() || line.quiet() {
            return;
        }
        let text = if face.caps == Some(true) {
            text.to_uppercase()
        } else {
            text.to_string()
        };
        self.any |= !text.trim().is_empty();
        let look = text_arguments(self.faces, face, &line.face);
        match line.items().last_mut() {
            Some(Item::Words(before, there)) if *before == look => there.push_str(&text),
            _ => line.items().push(Item::Words(look, text)),
        }
    }

    fn run_part(&mut self, n: Node, line: &mut Line, face: &Face, depth: usize) {
        match n.tag_name().name() {
            "t" => self.words(line, face, n.text().unwrap_or_default()),
            "noBreakHyphen" => self.words(line, face, "\u{2011}"),
            "sym" => {
                let c = symbol(attr(n, "font"), attr(n, "char"));
                self.words(line, face, &c.to_string());
            }
            "tab" if !line.quiet() => line.tab(None),
            "ptab" if !line.quiet() => line.tab(match attr(n, "alignment") {
                Some("center") => Some(Side::Centre),
                Some("right") => Some(Side::Right),
                _ => Some(Side::Left),
            }),
            "br" | "cr" if attr(n, "type").is_none_or(|t| t == "textWrapping") && !line.quiet() => {
                line.items().push(Item::Code("linebreak()".into()));
            }
            "fldChar" => match attr(n, "fldCharType") {
                Some("begin") => line.fields.push(Field {
                    instruction: String::new(),
                    face: face.clone(),
                    replaced: false,
                    showing: false,
                }),
                Some("separate") => self.field_shows(line),
                Some("end") => {
                    // One that has never been worked out has no words.
                    self.field_shows(line);
                    line.fields.pop();
                }
                _ => {}
            },
            "instrText" => {
                if let Some(f) = line.fields.last_mut().filter(|f| !f.showing) {
                    f.instruction.push_str(n.text().unwrap_or_default());
                }
            }
            "drawing" => self.drawing(n, line),
            "pict" | "object" => self.old_drawing(n, line),
            "AlternateContent" if depth < 4 => {
                if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                    for n in elements(inside) {
                        self.run_part(n, line, face, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn drawing(&mut self, node: Node, line: &mut Line) {
        let Some(at) = elements(node).next() else {
            return;
        };
        let size = child(at, "extent");
        let side = |name: &str| size.and_then(|s| emu(s, name)).unwrap_or(0.0).max(0.0);
        let (width, height) = (side("cx"), side("cy"));
        let about = find(at, "docPr");
        let name = about.and_then(|d| attr(d, "name")).unwrap_or("a drawing");
        let alt = about.and_then(|d| attr(d, "descr")).unwrap_or_default();
        let what = find(at, "graphicData").and_then(|g| elements(g).next());
        let Some(thing) = what.and_then(|w| self.thing(w, (width, height), (name, alt))) else {
            return;
        };
        self.any = true;
        if at.tag_name().name() == "inline" {
            line.items().push(Item::Drawing(format!("box({thing})")));
            return;
        }
        let s = self.sheet;
        let text = (s.width - s.left - s.right, s.height - s.top - s.bottom);
        // Where what it is placed from starts, and how long that is.
        let across = |from: &str| match from {
            "page" => (0.0, s.width),
            "leftMargin" | "insideMargin" => (0.0, s.left),
            "rightMargin" | "outsideMargin" => (s.width - s.right, s.right),
            _ => (s.left, text.0),
        };
        let up = |from: &str| match from {
            "page" => Some((0.0, s.height)),
            "margin" => Some((s.top, text.1)),
            "topMargin" => Some((0.0, s.top)),
            "bottomMargin" => Some((s.height - s.bottom, s.bottom)),
            // From the paragraph it is in.
            _ => None,
        };
        let place = |name: &str| find(at, name);
        let from = |n: Option<Node>| {
            n.and_then(|n| attr(n, "relativeFrom"))
                .unwrap_or_default()
                .to_string()
        };
        let offset = |n: Option<Node>, (start, long): (f64, f64), own: f64| -> f64 {
            let Some(n) = n else { return start };
            let said = |name: &str| child(n, name).and_then(|n| n.text()).map(str::trim);
            if let Some(o) = said("posOffset").and_then(|t| t.parse::<f64>().ok()) {
                return start + o / 12_700.0;
            }
            let share = said("pctPosHOffset").or_else(|| said("pctPosVOffset"));
            if let Some(o) = share.and_then(|t| t.parse::<f64>().ok()) {
                return start + long * o / 100_000.0;
            }
            match said("align") {
                Some("center") => start + (long - own) / 2.0,
                Some("right" | "bottom" | "outside") => start + long - own,
                _ => start,
            }
        };
        let (h, v) = (place("positionH"), place("positionV"));
        let x = offset(h, across(&from(h)), width);
        match up(&from(v)) {
            Some(there) => {
                let y = offset(v, there, height);
                self.fixed.push(format!(
                    "place(top + left, dx: {}, dy: {}, {thing})",
                    pt(x),
                    pt(y)
                ));
            }
            None => {
                let y = offset(v, (0.0, 0.0), 0.0);
                let round = ["wrapTopAndBottom", "wrapSquare", "wrapTight", "wrapThrough"];
                if round.iter().any(|w| child(at, w).is_some()) {
                    line.reach = line.reach.max(y + height);
                }
                line.placed.push(format!(
                    "place(left, dx: {}, dy: {}, {thing})",
                    pt(x - s.left),
                    pt(y)
                ));
            }
        }
    }

    /// A picture, a shape or a group of them, of this size in points.
    fn thing(&mut self, node: Node, size: (f64, f64), about: (&str, &str)) -> Option<String> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let out = match node.tag_name().name() {
            "pic" => self.picture(node, size, about.1),
            "wsp" => self.shape(node, size, about.0),
            "wgp" | "grpSp" => self.group(node, size, about),
            _ => {
                self.notes.add(Kind::Drawings, about.0);
                None
            }
        };
        self.depth -= 1;
        out
    }

    fn picture(&mut self, node: Node, (width, height): (f64, f64), alt: &str) -> Option<String> {
        let blip = find(node, "blip")?;
        // The sharp version first, where Word keeps two.
        let ids: Vec<&str> = find(blip, "svgBlip")
            .into_iter()
            .chain([blip])
            .filter_map(|b| attr(b, "embed"))
            .collect();
        let path = self.file(&ids)?;
        let crop = find(node, "srcRect");
        let cut = |side: &str| {
            let by = crop
                .and_then(|c| attr(c, side))
                .and_then(|v| v.parse::<f64>().ok());
            (by.unwrap_or(0.0) / 100_000.0).clamp(-0.9, 0.9)
        };
        let (l, t, r, b) = (cut("l"), cut("t"), cut("r"), cut("b"));
        let image = |w: f64, h: f64| {
            let alt = if alt.is_empty() {
                String::new()
            } else {
                format!(", alt: {}", string(alt))
            };
            format!(
                "image({}, width: {}, height: {}, fit: \"stretch\"{alt})",
                string(&path),
                pt(w),
                pt(h)
            )
        };
        if [l, t, r, b].iter().all(|c| c.abs() < 0.001) || l + r > 0.95 || t + b > 0.95 {
            return Some(image(width, height));
        }
        let (w, h) = (width / (1.0 - l - r), height / (1.0 - t - b));
        Some(format!(
            "box(width: {}, height: {}, clip: true, place(top + left, dx: {}, dy: {}, {}))",
            pt(width),
            pt(height),
            pt(-l * w),
            pt(-t * h),
            image(w, h)
        ))
    }

    /// The first of `ids` that Quoin can show, copied beside `lib.typ`.
    fn file(&mut self, ids: &[&str]) -> Option<String> {
        let mut missed = None;
        for id in ids {
            let Some(part) = self.relations.get(*id).cloned() else {
                continue;
            };
            if part.external {
                self.notes.add(Kind::PictureOnline, &part.target);
                return None;
            }
            let bytes = self.package.bytes(&part.target, MAX_PICTURE_BYTES);
            if let Some(path) = bytes.and_then(|b| self.pictures.add(&part.target, b)) {
                return Some(path);
            }
            missed = Some(part.target);
        }
        let missed = missed?;
        let name = missed.rsplit('/').next().unwrap_or(&missed);
        self.notes.add(Kind::PictureUnreadable, name);
        None
    }

    fn shape(&mut self, node: Node, (width, height): (f64, f64), name: &str) -> Option<String> {
        let settings = child(node, "spPr")?;
        let style = child(node, "style");
        // A shape says what it is filled with, or leaves it to its style.
        let themed = |reference: &str| {
            let r = child(style?, reference)?;
            if attr(r, "idx") == Some("0") {
                return None;
            }
            self.theme.fill(r)
        };
        let solid = |c: String| colour(&c);
        let fill = if child(settings, "noFill").is_some() {
            None
        } else if let Some(fill) = child(settings, "solidFill") {
            self.theme.fill(fill).map(solid)
        } else if let Some(steps) = child(settings, "gradFill") {
            self.gradient(steps)
        } else {
            themed("fillRef").map(solid)
        };
        let line = child(settings, "ln");
        let edge = match line {
            Some(l) if child(l, "noFill").is_some() => None,
            l => l
                .and_then(|l| child(l, "solidFill"))
                .and_then(|s| self.theme.fill(s))
                .or_else(|| themed("lnRef"))
                .map(|c| {
                    let width = l.and_then(|l| emu(l, "w")).unwrap_or(0.75);
                    format!("{} + {}", pt(width.clamp(0.1, 40.0)), colour(&c))
                }),
        };
        let kind = child(settings, "prstGeom")
            .and_then(|g| attr(g, "prst"))
            .unwrap_or("other");
        let text = find(node, "txbxContent");
        if kind == "line" || kind.starts_with("straightConnector") {
            let edge = edge?;
            let flip = child(settings, "xfrm").is_some_and(|x| {
                let on = |n: &str| matches!(attr(x, n), Some("1" | "true"));
                on("flipV") != on("flipH")
            });
            let (from, to) = if flip { (height, 0.0) } else { (0.0, height) };
            return Some(format!(
                "line(start: (0pt, {}), end: ({}, {}), stroke: {edge})",
                pt(from),
                pt(width),
                pt(to)
            ));
        }
        let plain = matches!(kind, "rect" | "roundRect" | "ellipse" | "flowChartProcess");
        if !plain && text.is_none() {
            self.notes.add(Kind::Drawings, name);
            return None;
        }
        let mut out = vec![
            format!("width: {}", pt(width)),
            format!("height: {}", pt(height)),
        ];
        if plain {
            out.extend(fill.map(|c| format!("fill: {c}")));
            out.extend(edge.map(|e| format!("stroke: {e}")));
        }
        if kind == "ellipse" && text.is_none() {
            return (out.len() > 2).then(|| format!("ellipse({})", out.join(", ")));
        }
        if kind == "roundRect" {
            out.push(format!("radius: {}", pt(width.min(height) / 6.0)));
        }
        let Some(text) = text else {
            return (out.len() > 2).then(|| format!("block({})", out.join(", ")));
        };
        let body = child(node, "bodyPr");
        let inset = |name: &str, usual: f64| body.and_then(|b| emu(b, name)).unwrap_or(usual);
        out.push(format!(
            "inset: (left: {}, top: {}, right: {}, bottom: {})",
            pt(inset("lIns", 7.2)),
            pt(inset("tIns", 3.6)),
            pt(inset("rIns", 7.2)),
            pt(inset("bIns", 3.6))
        ));
        let lines = self.story(text);
        let stands = match body.and_then(|b| attr(b, "anchor")) {
            Some("ctr") => "horizon",
            Some("b") => "bottom",
            _ => "top",
        };
        Some(format!(
            "block({}, align({stands}, {}))",
            out.join(", "),
            braced(&lines)
        ))
    }

    /// A fill that goes from colour to colour.
    fn gradient(&self, fill: Node) -> Option<String> {
        let mut steps: Vec<(f64, String)> = child(fill, "gsLst")
            .into_iter()
            .flat_map(elements)
            .filter_map(|g| {
                let at: f64 = attr(g, "pos")?.parse().ok()?;
                Some(((at / 1000.0).clamp(0.0, 100.0), self.theme.fill(g)?))
            })
            .collect();
        steps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, last) = (steps.first()?, steps.last()?);
        if first.1 == last.1 && steps.len() == 2 {
            return Some(colour(&first.1));
        }
        // Typst's steps start and end with the shape.
        let mut stops = vec![format!("({}, 0%)", colour(&first.1))];
        for (at, c) in steps.iter().filter(|(at, _)| *at > 0.0 && *at < 100.0) {
            stops.push(format!("({}, {}%)", colour(c), number(*at)));
        }
        stops.push(format!("({}, 100%)", colour(&last.1)));
        // In 60,000ths of a degree.
        let turn = child(fill, "lin").and_then(|l| attr(l, "ang"));
        let turn = turn.and_then(|a| a.parse::<f64>().ok()).unwrap_or(0.0) / 60_000.0;
        Some(format!(
            "gradient.linear({}, angle: {}deg)",
            stops.join(", "),
            number(turn)
        ))
    }

    fn group(
        &mut self,
        node: Node,
        (width, height): (f64, f64),
        about: (&str, &str),
    ) -> Option<String> {
        let own = child(node, "grpSpPr").and_then(|p| child(p, "xfrm"))?;
        let pair = |n: Node, name: &str, a: &str, b: &str| {
            let n = child(n, name)?;
            Some((emu(n, a)?, emu(n, b)?))
        };
        let start = pair(own, "chOff", "x", "y").unwrap_or((0.0, 0.0));
        let inner = pair(own, "chExt", "cx", "cy").filter(|(w, h)| *w > 0.0 && *h > 0.0);
        let inner = inner.unwrap_or((width, height));
        let scale = (width / inner.0, height / inner.1);
        let mut inside = Vec::new();
        for n in elements(node) {
            if !matches!(n.tag_name().name(), "pic" | "wsp" | "grpSp") {
                continue;
            }
            let settings = child(n, "spPr").or_else(|| child(n, "grpSpPr"));
            let Some(at) = settings.and_then(|s| child(s, "xfrm")) else {
                continue;
            };
            let (Some(from), Some(size)) = (pair(at, "off", "x", "y"), pair(at, "ext", "cx", "cy"))
            else {
                continue;
            };
            let size = (size.0 * scale.0, size.1 * scale.1);
            if let Some(thing) = self.thing(n, size, about) {
                let (x, y) = ((from.0 - start.0) * scale.0, (from.1 - start.1) * scale.1);
                inside.push(format!(
                    "place(top + left, dx: {}, dy: {}, {thing})",
                    pt(x),
                    pt(y)
                ));
            }
        }
        (!inside.is_empty()).then(|| {
            format!(
                "box(width: {}, height: {}, {})",
                pt(width),
                pt(height),
                braced(&inside)
            )
        })
    }

    /// Drawings as Word wrote them before 2010, and still does watermarks.
    fn old_drawing(&mut self, node: Node, line: &mut Line) {
        if let Some(words) = find(node, "textpath").and_then(|t| attr(t, "string")) {
            self.notes.add(Kind::Watermark, format!("“{words}”"));
            return;
        }
        let shape = find(node, "shape").or_else(|| find(node, "rect"));
        let Some(id) = find(node, "imagedata").and_then(|i| attr(i, "id")) else {
            if shape.is_some() || find(node, "group").is_some() {
                self.notes.add(Kind::Drawings, "a drawing");
            }
            return;
        };
        let style = shape.and_then(|s| attr(s, "style")).unwrap_or_default();
        let said = |name: &str| {
            style.split(';').find_map(|p| {
                let (key, value) = p.split_once(':')?;
                (key.trim() == name).then(|| value.trim())
            })
        };
        let length = |name: &str| said(name)?.strip_suffix("pt")?.parse::<f64>().ok();
        let (Some(width), Some(height)) = (length("width"), length("height")) else {
            self.notes.add(Kind::Drawings, "a drawing");
            return;
        };
        let Some(path) = self.file(&[id]) else {
            return;
        };
        self.any = true;
        let image = format!(
            "image({}, width: {}, height: {}, fit: \"stretch\")",
            string(&path),
            pt(width),
            pt(height)
        );
        if said("position") != Some("absolute") {
            line.items().push(Item::Drawing(format!("box({image})")));
        } else if said("mso-position-vertical") == Some("center") {
            self.fixed.push(format!("place(center + horizon, {image})"));
        } else {
            let (x, y) = (length("margin-left"), length("margin-top"));
            if find(node, "wrap")
                .and_then(|w| attr(w, "type"))
                .is_some_and(|t| t != "none")
            {
                line.reach = line.reach.max(y.unwrap_or(0.0) + height);
            }
            line.placed.push(format!(
                "place(left, dx: {}, dy: {}, {image})",
                pt(x.unwrap_or(0.0)),
                pt(y.unwrap_or(0.0))
            ));
        }
    }

    fn table(&mut self, node: Node) -> Option<String> {
        let columns: Vec<f64> = child(node, "tblGrid")
            .into_iter()
            .flat_map(elements)
            .filter_map(|c| points(c, "w"))
            .collect();
        if columns.is_empty() || columns.len() > 40 {
            return None;
        }
        let settings = child(node, "tblPr");
        let lines = settings.and_then(|s| child(s, "tblBorders"));
        let whole: f64 = columns.iter().sum();
        let text = self.sheet.width - self.sheet.left - self.sheet.right;
        // One as wide as the writing stays so when the margins change.
        let full = self.depth == 1 && (whole / text - 1.0).abs() < 0.06;
        let widths: Vec<String> = columns
            .iter()
            .map(|w| {
                if full {
                    format!("{}fr", number(w.max(0.1)))
                } else {
                    pt(*w)
                }
            })
            .collect();
        let rows: Vec<Vec<Node>> = elements(node)
            .filter(|n| n.tag_name().name() == "tr")
            .map(|r| {
                elements(r)
                    .filter(|n| n.tag_name().name() == "tc")
                    .collect()
            })
            .collect();
        let span = |cell: Node| {
            let n = of_cell(cell, "gridSpan").and_then(|g| attr(g, "val"));
            n.and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).max(1)
        };
        // Which column each starts in, and whether it only goes on from the
        // one above.
        let placed: Vec<Vec<(usize, Node, bool)>> = rows
            .iter()
            .map(|r| {
                let mut at = 0;
                r.iter()
                    .map(|c| {
                        let start = at;
                        at += span(*c);
                        let goes_on = of_cell(*c, "vMerge")
                            .is_some_and(|m| attr(m, "val") != Some("restart"));
                        (start, *c, goes_on)
                    })
                    .collect()
            })
            .collect();
        let mut cells = Vec::new();
        for (r, row) in placed.iter().enumerate() {
            for (start, cell, goes_on) in row {
                if *goes_on || *start >= columns.len() {
                    continue;
                }
                let across = span(*cell).min(columns.len() - start);
                let down = 1 + placed[r + 1..]
                    .iter()
                    .take_while(|row| row.iter().any(|(s, _, on)| s == start && *on))
                    .count();
                let mut out = vec![format!("x: {start}"), format!("y: {r}")];
                if across > 1 {
                    out.push(format!("colspan: {across}"));
                }
                if down > 1 {
                    out.push(format!("rowspan: {down}"));
                }
                let fill = of_cell(*cell, "shd").and_then(|s| attr(s, "fill"));
                if let Some(c) = fill
                    .and_then(crate::docx::styles::any_colour)
                    .filter(|c| c != "ffffff")
                {
                    out.push(format!("fill: {}", colour(&c)));
                    self.any = true;
                }
                let own = of_cell(*cell, "tcBorders");
                let edge = |side: &str, inside: bool, within: &str| {
                    let shared = if inside { within } else { side };
                    match own.and_then(|b| child(b, side)) {
                        Some(line) => rule(line),
                        None => lines.and_then(|b| child(b, shared)).and_then(rule),
                    }
                    .map(|r| format!("{side}: {}", stroke(&r)))
                };
                let strokes: Vec<String> = [
                    edge("top", r > 0, "insideH"),
                    edge("bottom", r + down < placed.len(), "insideH"),
                    edge("left", *start > 0, "insideV"),
                    edge("right", start + across < columns.len(), "insideV"),
                ]
                .into_iter()
                .flatten()
                .collect();
                if !strokes.is_empty() {
                    out.push(format!("stroke: ({})", strokes.join(", ")));
                    self.any = true;
                }
                let stands = match of_cell(*cell, "vAlign").and_then(|v| attr(v, "val")) {
                    Some("center") => "horizon",
                    Some("bottom") => "bottom",
                    _ => "top",
                };
                out.push(format!("align: {stands}"));
                let lines = self.story(*cell);
                cells.push(format!(
                    "grid.cell({}, {}),",
                    out.join(", "),
                    braced(&lines)
                ));
            }
        }
        if cells.is_empty() {
            return None;
        }
        let mut grid = String::from("grid(\n");
        let _ = writeln!(grid, "  columns: ({},),", widths.join(", "));
        // What Word leaves beside the words of a cell.
        let _ = writeln!(grid, "  inset: (x: 5.4pt, y: 0pt),");
        for c in cells {
            let _ = writeln!(grid, "  {}", c.replace('\n', "\n  "));
        }
        grid.push(')');
        let side = settings
            .and_then(|s| child(s, "jc"))
            .and_then(|j| attr(j, "val"));
        let left = settings
            .and_then(|s| child(s, "tblInd"))
            .and_then(|i| points(i, "w"));
        Some(match (side, left) {
            (Some("center"), _) => format!("align(center, {grid})"),
            (Some("right" | "end"), _) => format!("align(right, {grid})"),
            (_, Some(left)) if left.abs() > 0.5 => format!("pad(left: {}, {grid})", pt(left)),
            _ => grid,
        })
    }
}

/// A setting of a table's cell.
fn of_cell<'a, 'i>(cell: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    child(cell, "tcPr").and_then(|p| child(p, name))
}

fn written_part(part: &Part) -> String {
    let items: Vec<String> = part
        .items
        .iter()
        .map(|i| match i {
            Item::Words(look, words) if look.is_empty() => string(words),
            Item::Words(look, words) => format!("text({look}, {})", string(words)),
            Item::Code(code) | Item::Drawing(code) => code.clone(),
        })
        .collect();
    if part.number {
        // The template editor's tick for page numbers.
        format!("if look.page.numbers {}", braced(&items))
    } else {
        items.join("\n")
    }
}

/// Whether a setting such as `titlePg` is there and on.
pub(super) fn set(node: Node, name: &str) -> bool {
    child(node, name).is_some_and(is_on)
}

/// What goes on a page, by which page it is.
#[derive(Debug, Default)]
pub(super) struct Pages {
    pub(super) rest: Edge,
    /// The first page's, where it has its own.
    pub(super) first: Option<Edge>,
    pub(super) even: Option<Edge>,
}

impl Pages {
    pub(super) fn all(&self) -> impl Iterator<Item = &Edge> {
        [&self.rest]
            .into_iter()
            .chain(&self.first)
            .chain(&self.even)
    }
}

/// The kinds of page there are among these.
pub(super) fn kinds(pages: &[&Pages]) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::from(["rest"]);
    for p in pages {
        if p.first.is_some() {
            out.insert("first");
        }
        if p.even.is_some() {
            out.insert("even");
        }
    }
    out
}
