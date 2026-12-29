// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers the pages print, so that the writing can say the same: "Table
//! 1" where a cross-reference is and before the caption it points at, "1.1"
//! before a heading, "(1)" beside an equation. Only Typst knows them, as they come from what is before
//! the thing, and the word from the language and the template.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::{ControlFlow, Range};

use typst::foundations::{Content, NativeElement, Packed, Smart, StyleChain};
use typst::introspection::{Introspector, Location, Tag};
use typst::layout::{Frame, FrameItem};
use typst::math::EquationElem;
use typst::model::{
    BibliographyElem, FigureCaption, FigureElem, HeadingElem, OutlineElem, OutlineEntry, RefElem,
    RefForm, Supplement,
};
use typst::pdf::{PdfMarkerTag, PdfMarkerTagKind};
use typst::syntax::{Span, VirtualRoot};
use typst::text::TextItem;
use typst::{World, WorldExt};
use typst_layout::PagedDocument;

use crate::{Compiler, file_name};

/// What the pages print of the numbers in the document.
#[derive(Debug, Default, PartialEq)]
pub struct Printed {
    /// The words of each reference, by how it is written: `days` for
    /// `@days`, `days[Tab.]` for `@days[Tab.]`, and `days(page)` for one that
    /// gives the page. Citations are left out.
    pub references: BTreeMap<String, String>,
    /// What stands beside each heading, caption and equation that has a
    /// number.
    pub beside: Vec<Beside>,
    /// What each table of contents and list of sources has in it, in the
    /// order of the pages.
    pub contents: Vec<Contents>,
}

/// A table of contents, a list of figures or tables, or the sources that a
/// document cites.
#[derive(Debug, PartialEq)]
pub struct Contents {
    /// From the document's folder.
    pub file: String,
    /// Where its call begins, after the `#`.
    pub at: usize,
    /// It is a list of sources.
    pub sources: bool,
    pub lines: Vec<ContentsLine>,
}

/// One line of a table of contents, or one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentsLine {
    pub level: usize,
    /// What stands before the words, such as `1.1` or `Figure 2`.
    pub number: String,
    pub words: String,
    /// Empty where a template prints none.
    pub page: String,
}

/// What can have a number of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbered {
    Heading,
    Figure,
    Equation,
}

/// What stands before the words of a heading or a caption, such as `1.1` or
/// `Table 1:`, or at the side of an equation, such as `(1)`.
#[derive(Debug, PartialEq)]
pub struct Beside {
    /// From the document's folder.
    pub file: String,
    /// Where the heading, the equation, or the call of the figure or the
    /// equation, begins.
    pub at: usize,
    pub kind: Numbered,
    pub words: String,
}

impl Compiler {
    /// The numbers on the pages of the last good compile.
    pub fn printed(&self) -> Printed {
        self.last
            .as_ref()
            .map(|document| read(document, &self.world))
            .unwrap_or_default()
    }
}

pub(crate) fn read(document: &PagedDocument, world: &dyn World) -> Printed {
    let mut walk = Walk {
        world,
        out: Printed::default(),
        reference: None,
        figures: document
            .introspector()
            .query(&FigureElem::ELEM.select())
            .into_iter()
            .filter_map(|f| Some((f.location()?, f.span())))
            .collect(),
        titled: None,
        equation: None,
        listing: None,
        line: None,
        before: None,
        seen: HashSet::new(),
    };
    for page in document.pages() {
        walk.frame(&page.frame);
    }
    walk.out
}

/// How a reference that says what it points at is written, without its `@`.
fn written(reference: &Packed<RefElem>) -> Option<String> {
    let plain = StyleChain::default();
    let name = reference.target.resolve();
    if reference.form.get(plain) == RefForm::Page {
        return Some(format!("{name}(page)"));
    }
    // A citation points at no element.
    if !matches!(reference.element, Some(Some(_))) {
        return None;
    }
    match reference.supplement.get_ref(plain) {
        Smart::Auto => Some(name.to_string()),
        Smart::Custom(None) => Some(format!("{name}[]")),
        Smart::Custom(Some(Supplement::Content(own))) => {
            Some(format!("{name}[{}]", own.plain_text()))
        }
        Smart::Custom(Some(Supplement::Func(_))) => None,
    }
}

fn one_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `line` with its number and its page out of all that is `drawn` of it,
/// which has a word joiner before the page and may have dots up to it.
fn told_apart(mut line: ContentsLine, drawn: &str) -> ContentsLine {
    let (before, page) = drawn.rsplit_once('\u{2060}').unwrap_or((drawn, ""));
    line.page = one_line(page);
    let first = line.words.split(' ').next().unwrap_or_default();
    if let Some(at) = before.find(first) {
        line.number = one_line(&before[..at]);
    }
    line
}

/// A heading or a caption being drawn.
struct Titled {
    ends: Location,
    /// Where it is written.
    place: Span,
    kind: Numbered,
    /// The words of its own, from the document. What is drawn before them is
    /// the number.
    own: HashSet<Span>,
    words: String,
}

struct Walk<'a> {
    world: &'a dyn World,
    out: Printed,
    /// The reference being drawn: where it ends, how it is written and its
    /// words so far.
    reference: Option<(Location, String, String)>,
    /// Where each figure is written. One that floats is not drawn between
    /// where it begins and ends.
    figures: HashMap<Location, Span>,
    titled: Option<Titled>,
    /// The equation being drawn: where it ends and is written, and its
    /// number so far.
    equation: Option<(Location, Span, String)>,
    /// The table of contents being drawn: where it ends.
    listing: Option<(Location, Contents)>,
    /// The line of it being drawn: where it ends, and all that is drawn.
    line: Option<(Location, ContentsLine, String)>,
    /// What stands before a source, and where that ends.
    before: Option<(Location, String)>,
    /// A heading in a running head is drawn on every page.
    seen: HashSet<Location>,
}

impl Walk<'_> {
    fn frame(&mut self, frame: &Frame) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => self.frame(&group.frame),
                FrameItem::Text(text) => self.text(text),
                FrameItem::Tag(Tag::Start(content, _)) => {
                    if let Some(at) = content.location() {
                        self.start(content, at);
                    }
                }
                FrameItem::Tag(Tag::End(at, ..)) => self.end(*at),
                _ => {}
            }
        }
    }

    fn text(&mut self, text: &TextItem) {
        if let Some((.., words)) = &mut self.reference {
            words.push_str(&text.text);
        }
        if let Some((.., drawn)) = &mut self.line {
            drawn.push_str(&text.text);
        }
        if let Some((_, before)) = &mut self.before {
            before.push_str(&text.text);
        }
        // The number is written where the whole equation is, and what is in
        // the equation where that is.
        if let Some((_, place, number)) = &mut self.equation
            && text.glyphs.iter().all(|glyph| glyph.span.0 == *place)
        {
            number.push_str(&text.text);
        }
        let Some(titled) = &mut self.titled else {
            return;
        };
        let own = |span: &Span| titled.own.contains(span);
        // Glyphs go from left to right, whichever way the words do.
        let first = text.glyphs.iter().filter(|glyph| own(&glyph.span.0));
        match first.map(|glyph| glyph.range().start).min() {
            None => titled.words.push_str(&text.text),
            Some(first) => {
                titled.words.push_str(&text.text[..first]);
                self.number();
            }
        }
    }

    /// The words of its own begin, so what came before them is the number.
    fn number(&mut self) {
        let Some(titled) = self.titled.take() else {
            return;
        };
        self.found(titled.place, titled.kind, &titled.words);
    }

    fn found(&mut self, place: Span, kind: Numbered, words: &str) {
        let words = one_line(words);
        if words.is_empty() {
            return;
        }
        if let Some((file, range)) = self.place(place) {
            self.out.beside.push(Beside {
                file,
                at: range.start,
                kind,
                words,
            });
        }
    }

    /// Part of a source in the list of them: what stands before it, such as
    /// `[1]`, or all the rest.
    fn source(&mut self, part: &PdfMarkerTag, at: Location) {
        let Some((_, all)) = self.listing.as_mut().filter(|(_, all)| all.sources) else {
            return;
        };
        let line = || ContentsLine {
            level: 1,
            number: String::new(),
            words: String::new(),
            page: String::new(),
        };
        match part.kind {
            // It is a link to where the source is cited, which has no plain
            // text of its own.
            PdfMarkerTagKind::ListItemLabel => {
                all.lines.push(line());
                self.before = Some((at, String::new()));
            }
            PdfMarkerTagKind::BibEntry => {
                if all.lines.last().is_none_or(|last| !last.words.is_empty()) {
                    all.lines.push(line());
                }
                if let Some(last) = all.lines.last_mut() {
                    last.words = one_line(&part.body.plain_text());
                }
            }
            _ => {}
        }
    }

    /// Where something of the document's own is written.
    fn place(&self, span: Span) -> Option<(String, Range<usize>)> {
        let id = span
            .id()
            .filter(|id| matches!(id.root(), VirtualRoot::Project))?;
        Some((file_name(id), self.world.range(span)?))
    }

    fn start(&mut self, content: &Content, at: Location) {
        // They may begin with something that has no letters of its own, such
        // as a reference.
        if let Some(titled) = &self.titled
            && titled.own.contains(&content.span())
        {
            self.number();
        }
        if let Some(reference) = content.to_packed::<RefElem>() {
            if self.reference.is_none()
                && let Some(name) = written(reference)
                && !self.out.references.contains_key(&name)
            {
                self.reference = Some((at, name, String::new()));
            }
        } else if content.is::<OutlineElem>() || content.is::<BibliographyElem>() {
            if let Some((file, range)) = self.place(content.span()) {
                let all = Contents {
                    file,
                    at: range.start,
                    sources: content.is::<BibliographyElem>(),
                    lines: Vec::new(),
                };
                self.listing = Some((at, all));
            }
        } else if let Some(entry) = content.to_packed::<OutlineEntry>() {
            if self.listing.is_some() {
                let line = ContentsLine {
                    level: entry.level.get(),
                    number: String::new(),
                    words: entry
                        .body()
                        .map(|body| one_line(&body.plain_text()))
                        .unwrap_or_default(),
                    page: String::new(),
                };
                self.line = Some((at, line, String::new()));
            }
        } else if let Some(part) = content.to_packed::<PdfMarkerTag>() {
            self.source(part, at);
        } else if content.is::<EquationElem>() {
            // One inside another is part of it.
            if self.equation.is_none() && self.seen.insert(at) {
                self.equation = Some((at, content.span(), String::new()));
            }
        } else if let Some(heading) = content.to_packed::<HeadingElem>() {
            self.title(at, content.span(), Numbered::Heading, &heading.body);
        } else if let Some(caption) = content.to_packed::<FigureCaption>()
            && let Some(Some(figure)) = caption.figure_location
            && let Some(place) = self.figures.get(&figure).copied()
        {
            self.title(at, place, Numbered::Figure, &caption.body);
        }
    }

    fn title(&mut self, ends: Location, place: Span, kind: Numbered, body: &Content) {
        if !self.seen.insert(ends) {
            return;
        }
        let mut own = HashSet::new();
        let _ = body.traverse(&mut |part: Content| {
            if !part.span().is_detached() {
                own.insert(part.span());
            }
            ControlFlow::<()>::Continue(())
        });
        self.titled = Some(Titled {
            ends,
            place,
            kind,
            own,
            words: String::new(),
        });
    }

    fn end(&mut self, at: Location) {
        if self.before.as_ref().is_some_and(|open| open.0 == at)
            && let Some((_, before)) = self.before.take()
            && let Some(last) = self.listing.as_mut().and_then(|all| all.1.lines.last_mut())
        {
            last.number = one_line(&before);
        }
        if self.line.as_ref().is_some_and(|open| open.0 == at)
            && let Some((_, line, drawn)) = self.line.take()
            && let Some((_, all)) = &mut self.listing
        {
            all.lines.push(told_apart(line, &drawn));
        }
        if self.listing.as_ref().is_some_and(|open| open.0 == at)
            && let Some((_, all)) = self.listing.take()
        {
            self.out.contents.push(all);
        }
        if self.reference.as_ref().is_some_and(|open| open.0 == at)
            && let Some((_, name, words)) = self.reference.take()
        {
            let words = one_line(&words);
            if !words.is_empty() {
                self.out.references.insert(name, words);
            }
        }
        if self.titled.as_ref().is_some_and(|open| open.ends == at) {
            // Its own words never came, so what did cannot be told apart.
            self.titled = None;
        }
        if self.equation.as_ref().is_some_and(|open| open.0 == at)
            && let Some((_, place, words)) = self.equation.take()
        {
            self.found(place, Numbered::Equation, &words);
        }
    }
}
