// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes a Quoin template from a Word file (#312): the paper, the type, the
//! colours, the headings, the document's own styles, and what runs along
//! the top and bottom of its pages. The writing stays behind.
//!
//! What comes out is a template like any other (docs/TEMPLATES.md). What
//! the template editor changes goes in `look.toml`, and the rest in
//! `lib.typ`.

mod edges;
mod faces;

use std::collections::HashMap;
use std::fmt::Write as _;

use quoin_source::{STYLES_FILE, with_next, with_style};
use roxmltree::{Document, Node};

use super::package::{Package, Relation};
use super::styles::{Numbering, Styles, style_name};
use super::{opened, paper};
use crate::model::PageSize;
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;
use crate::typst::{language, number, string};
use crate::xml::{attr, child, elements};
use edges::{Edge, Edges, Pages, Sheet, braced, kinds, set, text_arguments};
use faces::{Face, Faces, Lines, Rule, Side, Theme, mixed, points};

/// Millimetres in a point.
const MM: f64 = 25.4 / 72.0;

/// The most of a document's own styles that come along.
const MOST_STYLES: usize = 40;

/// A template, but for the kit that every one has.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Template {
    /// By path in the document's folder.
    pub files: Vec<(String, Vec<u8>)>,
    /// The fonts it asks for.
    pub fonts: Vec<String>,
    /// What did not come across, in sentences for the person.
    pub notes: Vec<String>,
}

/// The parts of the file, with their relations.
struct Parts {
    package: Package,
    relations: HashMap<String, Relation>,
}

impl Parts {
    fn text(&mut self, kind: &str) -> Option<String> {
        let target = self
            .relations
            .values()
            .find(|r| r.kind == kind)?
            .target
            .clone();
        self.package.part(&target)
    }
}

/// Reads the Word file called `from` as a template called `title`.
pub fn template(bytes: Vec<u8>, from: &str, title: &str) -> Result<Template, String> {
    let (mut package, main) = opened(bytes)?;
    let text = package.part(&main).ok_or(super::NOT_WORD)?;
    let relations = package.relations(&main);
    let mut parts = Parts { package, relations };
    let tree = Document::parse(&text).map_err(|_| super::NOT_WORD)?;
    let body = child(tree.root_element(), "body").ok_or(super::NOT_WORD)?;

    let read = |text: &Option<String>, read: &dyn Fn(Node)| {
        if let Some(tree) = text.as_deref().and_then(|t| Document::parse(t).ok()) {
            read(tree.root_element());
        }
    };
    let theme = parts.text("theme");
    let theme = theme
        .as_deref()
        .and_then(|t| Document::parse(t).ok())
        .map(|t| Theme::read(t.root_element()))
        .unwrap_or_default();
    let styles_text = parts.text("styles");
    let mut faces = styles_text
        .as_deref()
        .and_then(|t| Document::parse(t).ok())
        .map(|t| Faces::read(t.root_element(), &theme))
        .unwrap_or_default();
    let styles = styles_text.as_deref().map(Styles::read).unwrap_or_default();
    let numbering = parts
        .text("numbering")
        .map(|t| Numbering::read(&t))
        .unwrap_or_default();
    let even = std::cell::Cell::new(false);
    read(&parts.text("settings"), &|root| {
        even.set(set(root, "evenAndOddHeaders"))
    });
    let sans = std::cell::RefCell::new(Vec::new());
    read(&parts.text("fontTable"), &|root| {
        let swiss = |f: &Node| child(*f, "family").and_then(|n| attr(n, "val")) == Some("swiss");
        let names = elements(root).filter(swiss).filter_map(|f| attr(f, "name"));
        sans.borrow_mut().extend(names.map(str::to_string));
    });
    faces.sans = sans.into_inner();

    let mut pictures = Pictures::default();
    let mut notes = Notes::default();
    let sections = sections(body);
    let sheet = sheet(sections.last().copied(), &mut notes, &sections);
    let relations = parts.relations.clone();
    let mut edges = Edges::new(
        &mut parts.package,
        &mut pictures,
        &mut notes,
        (&theme, &faces),
        sheet.points,
    );
    let header = pages(
        &mut edges,
        &relations,
        &sections,
        "headerReference",
        even.get(),
    );
    let footer = pages(
        &mut edges,
        &relations,
        &sections,
        "footerReference",
        even.get(),
    );
    edges.relations = relations;
    let start = edges.start(body);
    let uses = std::mem::take(&mut edges.uses);

    let own = own_styles(styles_text.as_deref(), &styles);
    let numbered = faces
        .named("heading 1")
        .and_then(|f| f.numbered.as_ref())
        .and_then(|(id, level)| numbering.lists.get(id)?.get(*level))
        .is_some_and(Option::is_some);
    let written = Written {
        from,
        faces: &faces,
        theme: &theme,
        sheet,
        header,
        footer,
        start,
        uses,
        numbered,
    };
    let mut out = Template::default();
    let (language, region) = language(styles.language(&super::words_in(body)).as_deref());
    let mut file = |name: &str, text: String| out.files.push((name.into(), text.into_bytes()));
    file("template/typst.toml", manifest(title));
    file("template/look.toml", written.look());
    file("template/lib.typ", written.library());
    file("main.typ", main_file(&language, region.as_deref(), &own));
    if !own.is_empty() {
        let source = own.iter().fold(String::new(), |source, s| {
            let source = with_style(&source, &s.0, s.1, &s.2);
            with_next(&source, &s.0, s.3.as_deref())
        });
        file(STYLES_FILE, source);
    }
    let pictures = pictures.files.into_iter();
    out.files
        .extend(pictures.map(|(path, bytes)| (format!("template/{path}"), bytes)));
    out.fonts = faces.asked.take();
    out.notes = notes.sentences();
    if body
        .descendants()
        .any(|n| n.tag_name().name() == "docPartGallery" && attr(n, "val") == Some("Cover Pages"))
    {
        out.notes.push("The cover page was left out.".into());
    }
    let words = body.descendants().any(|n| {
        n.tag_name().name() == "t"
            && n.text()
                .is_some_and(|t| t.chars().any(char::is_alphanumeric))
    });
    if words {
        out.notes.push("The writing in the file is not in the template. To bring it into a document, choose Import.".into());
    }
    Ok(out)
}

/// The document's sections, first to last, as they are now.
fn sections<'a, 'i>(body: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    body.descendants()
        .filter(|n| n.tag_name().name() == "sectPr")
        .filter(|n| !n.ancestors().any(|a| a.tag_name().name() == "sectPrChange"))
        .collect()
}

/// The page, and how far its header and footer are from its edges.
struct Paper {
    points: Sheet,
    size: PageSize,
    header: f64,
    footer: f64,
    columns: usize,
}

fn sheet(last: Option<Node>, notes: &mut Notes, all: &[Node]) -> Paper {
    let get =
        |s: Node, name: &str, a: &str| child(s, name).and_then(|n| points(n, a)).map(f64::abs);
    let shape =
        |s: Node| ["left", "right", "top", "bottom"].map(|a| get(s, "pgMar", a).map(f64::round));
    if all.windows(2).any(|w| shape(w[0]) != shape(w[1])) {
        notes.add(Kind::Sections, "");
    }
    let of = |name: &str, a: &str, usual: f64| last.and_then(|s| get(s, name, a)).unwrap_or(usual);
    let width = of("pgSz", "w", 595.28).max(72.0);
    let height = of("pgSz", "h", 841.89).max(72.0);
    // Margins that leave no room to write are a mistake in the file.
    let side = |name: &str, whole: f64| of("pgMar", name, 72.0).min(whole * 0.45);
    let columns = last
        .and_then(|s| child(s, "cols"))
        .and_then(|c| attr(c, "num"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    Paper {
        points: Sheet {
            width,
            height,
            top: side("top", height),
            bottom: side("bottom", height),
            left: side("left", width),
            right: side("right", width),
        },
        size: paper(width * MM / 10.0, height * MM / 10.0),
        header: of("pgMar", "header", 35.4).min(height * 0.4),
        footer: of("pgMar", "footer", 35.4).min(height * 0.4),
        columns: std::cmp::Ord::clamp(columns, 1, 4),
    }
}

/// The headers, or the footers, of the document. A section without one of
/// its own goes on with that of the one before.
fn pages(
    edges: &mut Edges,
    relations: &HashMap<String, Relation>,
    sections: &[Node],
    kind: &str,
    even: bool,
) -> Pages {
    let mut now: HashMap<&str, String> = HashMap::new();
    let mut each: Vec<HashMap<&str, String>> = Vec::new();
    for s in sections {
        for r in elements(*s).filter(|n| n.tag_name().name() == kind) {
            let part = attr(r, "id").and_then(|id| relations.get(id));
            if let Some(part) = part {
                now.insert(attr(r, "type").unwrap_or("default"), part.target.clone());
            }
        }
        each.push(now.clone());
    }
    let (Some(first), Some(last)) = (each.first(), each.last()) else {
        return Pages::default();
    };
    let mut read = |part: Option<&String>| part.and_then(|p| edges.edge(p)).unwrap_or_default();
    let rest = read(last.get("default"));
    // The page a document opens with is that of its first section.
    let opens = if set(sections[0], "titlePg") {
        Some(first.get("first"))
    } else if first.get("default") != last.get("default") {
        Some(first.get("default"))
    } else {
        None
    };
    Pages {
        first: opens.map(&mut read),
        even: even.then(|| read(last.get("even"))),
        rest,
    }
}

/// A style's name, whether it is for paragraphs, its look and what comes after.
type Own = (String, bool, quoin_source::StyleLook, Option<String>);

/// The styles the document made for itself, where they look like something.
fn own_styles(text: Option<&str>, styles: &Styles) -> Vec<Own> {
    let Some(tree) = text.and_then(|t| Document::parse(t).ok()) else {
        return Vec::new();
    };
    let mut out: Vec<Own> = Vec::new();
    let mut ids = Vec::new();
    for s in elements(tree.root_element()).filter(|n| n.tag_name().name() == "style") {
        let character = match attr(s, "type") {
            Some("character") => true,
            Some("paragraph") => false,
            _ => continue,
        };
        let Some((id, style)) = attr(s, "styleId").and_then(|id| Some((id, styles.by_id.get(id)?)))
        else {
            continue;
        };
        // Word makes a twin of a paragraph's style for words in it.
        let twin = character && child(s, "link").is_some();
        let role = styles.role(id);
        let plain = matches!(role, super::styles::Role::Own(_));
        if !style.custom || !plain || twin || set(s, "semiHidden") || set(s, "hidden") {
            continue;
        }
        let Some(look) = styles.look(id).own(character, styles.text_size()) else {
            continue;
        };
        let mut base = style_name(&style.shown);
        // The template's own functions, which a new document calls.
        if ["house", "prompt", "slot"].contains(&base.as_str()) {
            base.insert_str(0, "style-");
        }
        let mut name = base.clone();
        let mut n = 2;
        while out.iter().any(|(there, ..)| *there == name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        out.push((name, !character, look, None));
        ids.push(id);
        if out.len() == MOST_STYLES {
            break;
        }
    }
    let after = ids.iter().map(|id| {
        styles.after(id, |next| {
            let at = ids.iter().position(|i| *i == next)?;
            out[at].1.then(|| out[at].0.clone())
        })
    });
    let after: Vec<_> = after.collect();
    for (style, next) in out.iter_mut().zip(after) {
        style.3 = next.filter(|_| style.1);
    }
    out
}

/// Words that can stand in a comment. Typst ends a line at more characters
/// than count as control ones.
fn one_line(words: &str) -> String {
    let ends = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    words.replace(ends, " ")
}

fn manifest(title: &str) -> String {
    let slot = |name: &str, label: &str, hint: &str, more: &str| {
        format!(
            "\n[[tool.quoin.slots]]\nname = \"{name}\"\nlabel = \"{label}\"\nhint = \"{hint}\"\n{more}\n"
        )
    };
    format!(
        "[package]\nname = \"house\"\nversion = \"1.0.0\"\nentrypoint = \"lib.typ\"\n\n\
         [tool.quoin]\ntitle = {}\nkit = \"kit.typ\"\nlook = \"look.toml\"\nfunctions = [\"slot\"]\nprompts = [\"prompt\"]\n{}{}{}",
        string(title),
        slot(
            "title",
            "Title",
            "what the document is called",
            "kind = \"line\""
        ),
        slot(
            "subtitle",
            "Subtitle",
            "one line that says more",
            "kind = \"line\""
        ),
        slot(
            "body",
            "Text",
            "the document itself",
            "kind = \"text\"\nmain = true"
        ),
    )
}

/// What a new document starts with: the headings sketched, so that the
/// picture of the template shows its look.
fn main_file(language: &str, region: Option<&str>, own: &[Own]) -> String {
    let mut out = String::from("#import \"template/lib.typ\": *\n");
    if !own.is_empty() {
        let names: Vec<&str> = own.iter().map(|(name, ..)| name.as_str()).collect();
        let _ = writeln!(out, "#import \"/{STYLES_FILE}\": {}", names.join(", "));
    }
    let region = region
        .map(|r| format!(", region: {}", string(r)))
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "#set text(lang: {}{region})\n#show: house",
        string(language)
    );
    out.push_str("\n#slot(\"title\")\n\n\n\n#slot(\"subtitle\")\n\n\n\n#slot(\"body\")\n\n#prompt(level: 1)[First heading]\n\n#prompt[Write here.]\n\n#prompt(level: 2)[A smaller heading]\n\n#prompt[And here.]\n");
    out
}

struct Written<'a> {
    from: &'a str,
    faces: &'a Faces,
    theme: &'a Theme,
    sheet: Paper,
    header: Pages,
    footer: Pages,
    start: Edge,
    uses: edges::Uses,
    numbered: bool,
}

impl Written<'_> {
    fn heading(&self, level: usize) -> Face {
        let named = self.faces.named(&format!("heading {level}"));
        named.cloned().unwrap_or_else(|| Face {
            size: Some(self.size() * [1.5, 1.25, 1.1, 1.0][level - 1]),
            bold: Some(true),
            before: Some(12.0),
            after: Some(4.0),
            ..self.faces.normal.clone()
        })
    }

    fn title(&self) -> Face {
        self.faces.named("title").cloned().unwrap_or_else(|| Face {
            size: Some(self.size() * 2.2),
            ..self.heading(1)
        })
    }

    fn size(&self) -> f64 {
        self.faces.normal.size.unwrap_or(10.0)
    }

    fn body_font(&self) -> String {
        self.faces
            .normal
            .font
            .clone()
            .unwrap_or_else(|| "Source Serif 4".into())
    }

    fn heading_font(&self) -> String {
        self.heading(1).font.unwrap_or_else(|| self.body_font())
    }

    /// The space Typst has between lines, in ems: from the foot of one to
    /// the top of the capitals of the next. Most fonts' own lines are about
    /// 1.17 ems, of which the capitals are 0.7.
    fn leading(&self) -> f64 {
        let em = match self.faces.normal.lines {
            Some(Lines::Points(p)) => p / self.size(),
            Some(Lines::Times(n)) => n * 1.17,
            None => 1.17,
        };
        (em - 0.7).clamp(0.3, 2.0)
    }

    fn look(&self) -> String {
        let normal = &self.faces.normal;
        let colour = |f: &Face| f.colour.clone().unwrap_or_else(|| "000000".into());
        let first = colour(&self.heading(1));
        let link = self.faces.named("hyperlink").and_then(|f| f.colour.clone());
        let accent = link
            .or_else(|| self.theme.colour("hlink").cloned())
            .unwrap_or_else(|| first.clone());
        // The panels and lines take the organisation's own colour, faintly.
        let house = self
            .theme
            .colour("accent1")
            .cloned()
            .unwrap_or_else(|| first.clone());
        let mut out = format!(
            "# How this template looks, read from {}. Quoin's template editor\n\
             # writes this file, and lib.typ reads it. Sizes are in points and page\n\
             # measures in millimetres.\n\n[colours]\n",
            one_line(self.from)
        );
        let mut row = |key: &str, value: &str| {
            let _ = writeln!(out, "{key} = {value}");
        };
        let hex = |c: &str| format!("\"#{c}\"");
        row("text", &hex(&colour(normal)));
        row("headings", &hex(&first));
        for level in 2..=4 {
            let c = colour(&self.heading(level));
            if c != first {
                row(&format!("heading-{level}"), &hex(&c));
            }
        }
        row("accent", &hex(&accent));
        row("tint", &hex(&mixed(&house, "ffffff", 0.08)));
        row("rule", &hex(&mixed(&house, "ffffff", 0.4)));
        row("\n[fonts]\nbody", &string(&self.body_font()));
        row("headings", &string(&self.heading_font()));
        row("size", &number(self.size()));
        row("leading", &number(self.leading()));
        // The space after a paragraph, in points.
        row(
            "spacing",
            &number(
                normal
                    .after
                    .unwrap_or(0.0)
                    .max(normal.before.unwrap_or(0.0)),
            ),
        );
        row(
            "justify",
            if normal.side == Some(Side::Both) {
                "true"
            } else {
                "false"
            },
        );
        row(
            "\n[headings]\ntitle",
            &number(self.title().size.unwrap_or(24.0)),
        );
        for level in 1..=4 {
            let size = self.heading(level).size.unwrap_or(self.size());
            row(&format!("level-{level}"), &number(size));
        }
        out.push_str("\n[page]\n");
        let mut row = |key: &str, value: &str| {
            let _ = writeln!(out, "{key} = {value}");
        };
        if let PageSize::Named(name, _) = &self.sheet.size {
            row("paper", &string(name));
        }
        let s = self.sheet.points;
        for (key, side) in [
            ("top", s.top),
            ("bottom", s.bottom),
            ("left", s.left),
            ("right", s.right),
        ] {
            row(key, &number((side * MM * 10.0).round() / 10.0));
        }
        row("columns", &self.sheet.columns.to_string());
        if let Some(on) = self.numbers() {
            row("numbers", if on { "true" } else { "false" });
        }
        row("\n[grid]\ncolumns", "12");
        row("rows", "16");
        row("gutter", "5");
        out
    }

    /// Whether pages show their numbers. `None` where the footer has other
    /// things in it, and no place for one.
    fn numbers(&self) -> Option<bool> {
        let edges = || self.header.all().chain(self.footer.all());
        if edges().any(|e| e.numbers) {
            Some(true)
        } else {
            self.footer
                .all()
                .all(|e| *e == Edge::default())
                .then_some(false)
        }
    }

    fn library(&self) -> String {
        let mut out = format!(
            "// Made by Quoin from {}. Colours, type and margins are in look.toml, and\n\
             // the slots in typst.toml. What Word sets out by hand, such as the header,\n\
             // is here, with its measures in points.\n\n\
             #import \"kit.typ\": colour, dress, held, lay-out, pour, prompt, put, sheet, shows, slot\n\n\
             #let look = toml(\"look.toml\")\n",
            one_line(self.from)
        );
        let all = [&self.header, &self.footer];
        let runs = all.iter().any(|p| p.all().any(|e| *e != Edge::default()))
            || self.start != Edge::default();
        if runs {
            out.push_str(&self.running());
        }
        out.push_str(&self.house(runs));
        out
    }

    /// The headers, the footers, and what is fixed on the page.
    fn running(&self) -> String {
        let mut out = String::new();
        if self.uses.number {
            out.push_str("\n#let number = context counter(page).display(\"1\")\n");
        }
        if self.uses.total {
            out.push_str("\n#let total = context counter(page).final().first()\n");
        }
        if self.uses.section {
            out.push_str("\n/// The heading that a page is under.\n#let section = context {\n  let so-far = query(heading.where(level: 1)).filter(h => h.location().page() <= here().page())\n  if so-far.len() > 0 { so-far.last().body }\n}\n");
        }
        out.push_str("\n/// What runs along each page, by which page it is. `called` is the title.\n#let running(called) = {\n");
        let mut lines = Vec::new();
        let edge = |e: &Edge| {
            if e.flow.is_empty() {
                "none".to_string()
            } else {
                braced(&e.flow)
            }
        };
        let behind = |kind: &str| {
            let of = |p: &'_ Pages| -> Vec<String> {
                let e = match kind {
                    "first" => p.first.as_ref(),
                    "even" => p.even.as_ref(),
                    _ => None,
                };
                e.unwrap_or(&p.rest).fixed.clone()
            };
            let mut all = [of(&self.header), of(&self.footer)].concat();
            if kind == "first" {
                all.extend(self.start.fixed.iter().cloned());
            }
            if all.is_empty() {
                "none".to_string()
            } else {
                braced(&all)
            }
        };
        for (name, pages) in [("header", &self.header), ("footer", &self.footer)] {
            lines.push(format!("let {name} = {}", edge(&pages.rest)));
            for (kind, own) in [("first", &pages.first), ("even", &pages.even)] {
                if let Some(own) = own {
                    lines.push(format!("let {kind}-{name} = {}", edge(own)));
                }
            }
        }
        let kinds = kinds(&[&self.header, &self.footer]);
        let own_start = !self.start.fixed.is_empty();
        lines.push(format!("let behind = {}", behind("rest")));
        for kind in ["first", "even"] {
            if kinds.contains(kind) || (kind == "first" && own_start) {
                lines.push(format!("let {kind}-behind = {}", behind(kind)));
            }
        }
        let which = |name: &str, first: bool, even: bool| {
            format!(
                "{name}: (rest: {name}, first: {}{name}, even: {}{name})",
                if first { "first-" } else { "" },
                if even { "even-" } else { "" }
            )
        };
        lines.push(format!(
            "(\n  {},\n  {},\n  {},\n)",
            which(
                "header",
                self.header.first.is_some(),
                self.header.even.is_some()
            ),
            which(
                "footer",
                self.footer.first.is_some(),
                self.footer.even.is_some()
            ),
            which(
                "behind",
                kinds.contains("first") || own_start,
                kinds.contains("even")
            ),
        ));
        for l in lines {
            let _ = writeln!(out, "  {}", l.replace('\n', "\n  "));
        }
        out.push_str("}\n");
        out.push_str(
            "\n/// The one for the page it is on.\n\
             #let on-page(edge) = context {\n\
             \x20 let page = here().page()\n\
             \x20 if page == 1 { edge.first } else if calc.even(page) { edge.even } else { edge.rest }\n\
             }\n\
             \n/// Lines as high as Word has them, so that things stand where they did.\n\
             #let set-out(edge) = {\n\
             \x20 set text(top-edge: \"ascender\", bottom-edge: \"descender\")\n\
             \x20 set par(leading: 0pt, spacing: 0pt, justify: false)\n\
             \x20 edge\n\
             }\n",
        );
        out
    }

    /// One `show` rule for each thing about a heading or the title that the
    /// kit does not do.
    fn dressed(&self, what: &str, face: &Face, size: &str, colour: &str) -> String {
        let mut out = String::new();
        let first = self.heading_font();
        let mut text = vec![format!("size: {size}"), format!("fill: {colour}")];
        text.push(format!(
            "weight: \"{}\"",
            if face.bold == Some(true) {
                "bold"
            } else {
                "regular"
            }
        ));
        if face.italic == Some(true) {
            text.push("style: \"italic\"".into());
        }
        if let Some(font) = face.font.as_ref().filter(|f| **f != first) {
            text.push(format!("font: {}", self.faces.stack(font)));
        }
        let _ = writeln!(out, "  show {what}: set text({})", text.join(", "));
        let mut block = vec![
            format!(
                "above: {}pt + look.fonts.leading * look.fonts.size * 1pt",
                number(face.before.unwrap_or(0.0))
            ),
            format!(
                "below: {}pt + look.fonts.leading * look.fonts.size * 1pt",
                number(face.after.unwrap_or(0.0))
            ),
        ];
        let lines: Vec<(&str, &Rule)> = [("top", &face.over_line), ("bottom", &face.under_line)]
            .into_iter()
            .filter_map(|(side, r)| Some((side, r.as_ref()?)))
            .collect();
        if !lines.is_empty() {
            let of = |f: &dyn Fn(&Rule) -> String| -> String {
                let all: Vec<String> = lines
                    .iter()
                    .map(|(s, r)| format!("{s}: {}", f(r)))
                    .collect();
                all.join(", ")
            };
            block.push("width: 100%".into());
            block.push(format!(
                "stroke: ({})",
                of(&|r| format!(
                    "{}pt + rgb({})",
                    number(r.width),
                    string(&format!("#{}", r.colour))
                ))
            ));
            block.push(format!(
                "inset: ({})",
                of(&|r| format!("{}pt + 0.25em", number(r.space)))
            ));
        }
        let _ = writeln!(out, "  show {what}: set block({})", block.join(", "));
        match face.side {
            Some(Side::Centre) => {
                let _ = writeln!(out, "  show {what}: set align(center)");
            }
            Some(Side::Right) => {
                let _ = writeln!(out, "  show {what}: set align(right)");
            }
            _ => {}
        }
        if face.caps == Some(true) {
            let _ = writeln!(out, "  show {what}: upper");
        }
        out
    }

    fn house(&self, runs: bool) -> String {
        let normal = &self.faces.normal;
        let mut out = String::from(
            "\n#let house(body) = {\n\
             \x20 let slots = pour(body, toml(\"typst.toml\"))\n\
             \x20 let called = held(slots, \"title\")\n\
             \x20 // The kit steps headings up by a scale. Here each has a size of its own.\n\
             \x20 show: dress.with((..look, fonts: (scale: 1.2, ..look.fonts)))\n",
        );
        // Where a font is missing, one that is like it stands in.
        let like = |key: &str, font: &str| {
            let stack = self.faces.stack(font);
            format!("(look.fonts.{key}{}", &stack[string(font).len() + 1..])
        };
        let _ = writeln!(out, "  set text(font: {})", like("body", &self.body_font()));
        let heads = like("headings", &self.heading_font());
        let _ = writeln!(
            out,
            "  show selector.or(title, heading): set text(font: {heads})"
        );
        out.push_str("  set par(spacing: look.fonts.leading * 1em + look.fonts.spacing * 1pt)\n");
        let face = self.title();
        let colour = |c: &Option<String>| c.clone().unwrap_or_else(|| "000000".into());
        let first = colour(&self.heading(1).colour);
        let title = colour(&face.colour);
        let paint = |c: &str| {
            if c == first {
                "colour(look, \"headings\")".to_string()
            } else {
                format!("rgb({})", string(&format!("#{c}")))
            }
        };
        out.push_str(&self.dressed("title", &face, "look.headings.title * 1pt", &paint(&title)));
        for level in 1..=4 {
            let face = self.heading(level);
            let own = colour(&face.colour) != first;
            let name = if own {
                format!("heading-{level}")
            } else {
                "headings".into()
            };
            out.push_str(&self.dressed(
                &format!("heading.where(level: {level})"),
                &face,
                &format!("look.headings.level-{level} * 1pt"),
                &format!("colour(look, \"{name}\")"),
            ));
        }
        if self.numbered {
            out.push_str("  set heading(numbering: \"1.1\")\n");
        }

        let subtitle = self
            .faces
            .named("subtitle")
            .cloned()
            .unwrap_or_else(|| Face {
                size: Some(self.size() * 1.3),
                ..normal.clone()
            });
        let look = text_arguments(self.faces, &subtitle, normal);
        let words = "put(slots, \"subtitle\")";
        let words = if look.is_empty() {
            words.to_string()
        } else {
            format!("text({look}, {words})")
        };
        let words = match subtitle.side {
            Some(Side::Centre) => format!("align(center, {words})"),
            Some(Side::Right) => format!("align(right, {words})"),
            _ => words,
        };
        let _ = write!(
            out,
            "\n  let front = {{\n\
             \x20   if shows(slots, \"title\") {{\n\
             \x20     v({}pt + look.headings.title * 0.3pt)\n\
             \x20     title(put(slots, \"title\"))\n\
             \x20   }}\n\
             \x20   if shows(slots, \"subtitle\") {{\n\
             \x20     block(below: {}pt + look.fonts.leading * look.fonts.size * 1pt, {words})\n\
             \x20   }}\n\
             \x20 }}\n\n\
             \x20 set document(title: called)\n",
            number(face.before.unwrap_or(0.0)),
            number(subtitle.after.unwrap_or(8.0).max(6.0))
        );
        let mut page = Vec::new();
        page.push(match &self.sheet.size {
            PageSize::Named(_, _) => "..sheet(look)".to_string(),
            PageSize::Custom(..) => "..sheet((page: (paper: \"a4\", ..look.page)))".to_string(),
        });
        match self.sheet.size {
            PageSize::Named(_, true) => page.push("flipped: true".into()),
            PageSize::Named(_, false) => {}
            PageSize::Custom(w, h) => {
                page.push(format!("width: {}cm", number(w)));
                page.push(format!("height: {}cm", number(h)));
            }
        }
        page.push("columns: look.page.columns".into());
        if self.numbers().is_some() {
            page.push("numbering: if look.page.numbers { \"1\" }".into());
        }
        let paper = format!("set page(\n  {},\n)", page.join(",\n  "));
        let mut pages = Vec::new();
        // What stands above the writing on the first page.
        let mut head = Vec::new();
        let own_footer = self.numbers() != Some(false);
        if runs {
            pages.push("let edges = running(called)".into());
            pages.push(format!(
                "// A header higher than the margin moves the words down, as in Word.\n\
                 let across = if page.flipped {{ page.height }} else {{ page.width }}\n\
                 let wide = across - (look.page.left + look.page.right) * 1mm\n\
                 let high(edge) = if edge == none {{ 0pt }} else {{ measure(width: wide, set-out(edge)).height + look.fonts.size * 0.4pt }}\n\
                 let above = calc.max(look.page.top * 1mm, ..(\"rest\", \"even\").map(k => {header}pt + high(edges.header.at(k))))\n\
                 let below = calc.max(look.page.bottom * 1mm, ..(\"rest\", \"first\", \"even\").map(k => {footer}pt + high(edges.footer.at(k))))",
                header = number(self.sheet.header),
                footer = number(self.sheet.footer),
            ));
            let mut second = vec![
                "margin: (top: above, bottom: below, left: look.page.left * 1mm, right: look.page.right * 1mm)".to_string(),
                "header-ascent: 0pt".into(),
                format!("header: align(top, pad(top: {}pt, set-out(on-page(edges.header))))", number(self.sheet.header)),
            ];
            if own_footer {
                second.push("footer-descent: 0pt".into());
                second.push(format!(
                    "footer: align(bottom, pad(bottom: {}pt, set-out(on-page(edges.footer))))",
                    number(self.sheet.footer)
                ));
            }
            second.push("background: set-out(on-page(edges.behind))".into());
            pages.push(format!("set page(\n  {},\n)", second.join(",\n  ")));
            head.push(format!(
                "v(calc.max(0pt, {}pt + high(edges.header.first) - above))",
                number(self.sheet.header)
            ));
        }
        if !self.start.flow.is_empty() {
            head.push(format!("set-out({})", braced(&self.start.flow)));
        }
        if !head.is_empty() {
            head.push("front".into());
            pages.push(format!("let front = {}", braced(&head)));
        }
        pages.push("if look.page.columns > 1 {\n  place(top, scope: \"parent\", float: true, clearance: 2em, front)\n} else {\n  front\n}".into());
        pages.push("put(slots, \"body\")".into());
        // The paper's size can only be asked for inside what it was set for.
        let pages = if runs {
            braced(&[paper, format!("context {}", braced(&pages))])
        } else {
            braced(&[vec![paper], pages].concat())
        };
        let _ = write!(
            out,
            "  lay-out(\n    flow: {{\n      front\n      put(slots, \"body\")\n    }},\n    pages: {},\n  )\n}}\n",
            pages.replace('\n', "\n    ")
        );
        out
    }
}
