// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations as the pages draw them, for the writing (#291). Each is laid out
//! on a page of its own with what its file defines, so `$vec(x) dot v$` looks
//! right when `v` is the document's own. One that will not draw on its own
//! has no drawing, and the writing shows its source instead. What stands on
//! its own in the item of a list, such as a table or code (#423), is drawn in
//! the same way, as wide as the words are.

use serde::Serialize;
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, Source, SyntaxKind, SyntaxNode};
use typst_html::{HtmlDocument, HtmlOptions};
use typst_layout::PagedDocument;

use crate::data::DrawingWorld;
use crate::{Compiler, World, project_file};

/// The size each is drawn at, in points. The writing scales it to its own.
const SIZE: f64 = 10.0;

/// The most drawn in one go: one that fails makes the rest be drawn again.
const TOGETHER: usize = 40;

/// Before each equation, to see where its line is. Nothing else draws a
/// rectangle of this width.
const MARK: f64 = 0.001_234;

/// How wide the words are that a table in the item of a list stands under.
const WIDE: f64 = 400.0;

/// How one equation looks. The lengths are shares of the size of the words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EquationDrawing {
    /// Drawn in the colour of the words around it, unless it has its own.
    pub svg: String,
    pub width: f64,
    pub height: f64,
    /// How far it goes below the line it stands on.
    pub below: f64,
    /// As MathML, for a copy of it that goes into Word (#560). Empty where
    /// there is none.
    pub mathml: String,
}

/// What `source` sets up that an equation may need: its definitions, what it
/// imports, and how it wants maths to look.
fn definitions(source: &Source) -> String {
    let mut out = String::new();
    for node in source.root().children() {
        let wanted = match node.kind() {
            SyntaxKind::LetBinding | SyntaxKind::ModuleImport => true,
            SyntaxKind::ShowRule => sets_maths(node),
            _ => false,
        };
        if wanted {
            out.push('#');
            out.push_str(&node.full_text());
            out.push('\n');
        }
    }
    out
}

/// How `source` wants what stands in an item to look, for [`Compiler::draw_equations`]:
/// its settings and rules but for the page, the size of the words, and rules
/// for the whole document, such as a template's.
fn looks(source: &Source) -> String {
    const NOT_HERE: [&str; 5] = ["page", "document", "par", "heading", "outline"];
    let mut out = String::new();
    for node in source.root().children() {
        let text = node.full_text();
        let wanted = match node.kind() {
            SyntaxKind::SetRule => {
                let of = text.trim_start_matches("set").trim_start();
                !NOT_HERE.iter().any(|name| of.starts_with(name))
            }
            SyntaxKind::ShowRule => {
                let what = text.trim_start_matches("show").split(':').next();
                what.is_some_and(|w| !w.trim().is_empty() && !w.contains("figure"))
            }
            _ => false,
        };
        if wanted {
            out.push_str(&format!("#{text}\n"));
        }
    }
    // Its number is worked out from the whole document.
    out.push_str(&format!(
        "#set text(size: {SIZE}pt)\n#show figure.caption: it => it.body\n"
    ));
    out
}

/// Whether a show rule is `#show math.equation: set text(...)`, which is how a
/// document chooses the font of its maths.
fn sets_maths(rule: &SyntaxNode) -> bool {
    let text = rule.full_text();
    let Some((what, how)) = text.trim_start_matches("show").split_once(':') else {
        return false;
    };
    what.trim() == "math.equation" && how.trim_start().starts_with("set text(")
}

/// Where the mark is in `frame`, from its top.
fn line_of(frame: &Frame, top: f64) -> Option<f64> {
    frame.items().find_map(|(at, item)| {
        let y = top + at.y.to_pt();
        match item {
            FrameItem::Group(group) => line_of(&group.frame, y),
            FrameItem::Shape(shape, _) => {
                let size = shape.geometry.bbox(None).size();
                ((size.x.to_pt() - MARK).abs() < 1e-6).then_some(y + size.y.to_pt())
            }
            _ => None,
        }
    })
}

impl Compiler {
    /// Draws each equation of `file`, written with its dollars, or gives
    /// nothing for one that needs more than its file defines.
    pub fn draw_equations(&self, file: &str, equations: &[String]) -> Vec<Option<EquationDrawing>> {
        let Ok(id) = project_file(file) else {
            return vec![None; equations.len()];
        };
        let source = self.world.source(id).ok();
        let set_up = source.as_ref().map(definitions).unwrap_or_default();
        let looks = source.as_ref().map(looks).unwrap_or_default();
        let folder = file.rsplit_once('/').map(|(f, _)| f).unwrap_or_default();
        let Ok(at) = project_file(&format!("{folder}/quoin-equations.typ")) else {
            return vec![None; equations.len()];
        };
        let mut out = Vec::with_capacity(equations.len());
        for some in equations.chunks(TOGETHER) {
            self.draw_some(at, &[&set_up, &looks], some, &mut out);
        }
        out
    }

    /// Draws `equations` together, and in halves when one of them will not.
    fn draw_some(
        &self,
        at: FileId,
        set_up: &[&str; 2],
        equations: &[String],
        out: &mut Vec<Option<EquationDrawing>>,
    ) {
        if let Some(drawn) = self.draw_all(at, set_up, equations) {
            out.extend(drawn);
        } else if equations.len() > 1 {
            let (first, second) = equations.split_at(equations.len() / 2);
            self.draw_some(at, set_up, first, out);
            self.draw_some(at, set_up, second, out);
        } else {
            out.push(None);
        }
    }

    /// Writes each of `equations` as MathML, in halves when one of them has
    /// none.
    fn write_maths(&self, at: FileId, set_up: &str, equations: &[&str], out: &mut Vec<String>) {
        if equations.is_empty() {
            return;
        }
        let mut text = format!("{set_up}\n#set math.equation(numbering: none)\n");
        for equation in equations {
            text.push_str(&format!("#block[{equation}]\n"));
        }
        let world = DrawingWorld {
            world: &self.world,
            main: Source::new(at, text),
            library: None,
            web: true,
        };
        let page = typst::compile::<HtmlDocument>(&world).output.ok();
        let page = page.and_then(|p| typst_html::html(&p, &HtmlOptions::default()).ok());
        let page = page.unwrap_or_default();
        let made: Vec<String> = page
            .match_indices("<math")
            .filter_map(|(i, _)| {
                let end = page[i..].find("</math>")?;
                Some(page[i..i + end + "</math>".len()].to_string())
            })
            .collect();
        match equations {
            _ if made.len() == equations.len() => out.extend(made),
            [_] => out.push(String::new()),
            _ => {
                let (first, second) = equations.split_at(equations.len() / 2);
                self.write_maths(at, set_up, first, out);
                self.write_maths(at, set_up, second, out);
            }
        }
    }

    fn draw_all(
        &self,
        at: FileId,
        set_up: &[&str; 2],
        equations: &[String],
    ) -> Option<Vec<Option<EquationDrawing>>> {
        let [set_up, looks] = set_up;
        let mut text = format!(
            "{set_up}\n#set page(width: auto, height: auto, margin: 0pt, fill: none, header: none, footer: none)\n#set text(size: {SIZE}pt, top-edge: \"bounds\", bottom-edge: \"bounds\")\n#set math.equation(numbering: none)\n"
        );
        for equation in equations {
            // One that is not whole would take the rest with it.
            if !typst::syntax::parse(equation)
                .errors_and_warnings()
                .0
                .is_empty()
            {
                return None;
            }
            if !equation.starts_with('$') {
                // Rules hold to the end of the brackets that they are in.
                text.push_str(&format!(
                    "#page(width: {WIDE}pt)[{looks}#place(rect(width: {MARK}pt, height: 0.5pt, fill: white.transparentize(100%)))#block(width: 100%, above: 0pt)[{}\n]]\n",
                    equation.trim()
                ));
                continue;
            }
            // A line of its own would leave the mark behind: a box keeps the two together.
            text.push_str(&format!(
                "#page[#box(rect(width: {MARK}pt, height: 0.5pt, fill: white.transparentize(100%)))#box[{}]]\n",
                equation.trim()
            ));
        }
        let world = DrawingWorld {
            world: &self.world,
            main: Source::new(at, text),
            library: None,
            web: false,
        };
        let document = typst::compile::<PagedDocument>(&world).output.ok()?;
        let pages = document.pages();
        if pages.len() != equations.len() {
            return None;
        }
        let maths: Vec<&str> = equations
            .iter()
            .filter(|e| e.starts_with('$'))
            .map(|e| e.trim())
            .collect();
        let mut written = Vec::with_capacity(maths.len());
        self.write_maths(at, set_up, &maths, &mut written);
        let mut written = written.into_iter();
        let mut one = |(page, equation): (&typst_layout::Page, &String)| {
            let is_maths = equation.starts_with('$');
            let mathml = is_maths.then(|| written.next()).flatten();
            let height = page.frame.height().to_pt();
            let line = line_of(&page.frame, 0.0)?;
            let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
            Some(EquationDrawing {
                svg: svg.replace("\"#000000\"", "\"currentColor\""),
                width: page.frame.width().to_pt() / SIZE,
                height: height / SIZE,
                // What is no equation stands on the line, as a picture does.
                below: match is_maths {
                    true => (height - line) / SIZE,
                    false => 0.0,
                },
                mathml: mathml.unwrap_or_default(),
            })
        };
        Some(pages.iter().zip(equations).map(&mut one).collect())
    }
}
