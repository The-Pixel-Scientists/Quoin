// SPDX-License-Identifier: AGPL-3.0-or-later
//! The contents list of a Word document (issue #214): a table of contents to
//! Word, which can bring it up to date, with the pages the headings are on.

use std::fmt::Write as _;
use std::ops::ControlFlow;

use typst::foundations::{Content, NativeElement, Selector, StyleChain};
use typst::model::{
    FigureElem, FootnoteBody, FootnoteElem, HeadingElem, Numbering, NumberingPattern,
};
use typst_html::{HtmlElement, HtmlNode};
use typst_layout::PagedDocument;

use crate::docx::{RunStyle, Writer};
use crate::dom::{attr, tag};

/// The level of each heading, or none for a caption, with its words and the
/// number of the page it is on, as printed.
pub(crate) type Pages = Vec<(Option<usize>, String, String)>;

/// Read from the pages as they were last drawn. Word sets the text again in
/// its own way, so its pages may come out a little different.
pub(crate) fn pages(drawn: Option<&PagedDocument>) -> Pages {
    let Some(document) = drawn else {
        return Vec::new();
    };
    let introspector = document.introspector();
    let selector = Selector::Or(
        [
            Selector::Elem(HeadingElem::ELEM, None),
            Selector::Elem(FigureElem::ELEM, None),
        ]
        .into_iter()
        .collect(),
    );
    introspector
        .elements()
        .query(&selector)
        .iter()
        .filter_map(|el| {
            let (level, words) = match el.to_packed::<HeadingElem>() {
                Some(heading) => {
                    let level = heading.resolve_level(StyleChain::default()).get();
                    (Some(level), without_notes(&heading.body))
                }
                None => {
                    let figure = el.to_packed::<FigureElem>()?;
                    let caption = figure.caption.get_cloned(StyleChain::default())?;
                    (None, without_notes(&caption.body))
                }
            };
            let at = introspector.position(el.location()?)?.page.get();
            let page = document.pages().get(at - 1)?;
            let page = match &page.numbering {
                // Without the words round it, which a list leaves out too.
                Some(Numbering::Pattern(pattern)) => {
                    let kind = pattern.pieces.first().map(|(_, kind)| *kind);
                    let sign = kind.and_then(|kind| kind.shorthand());
                    let alone = sign.and_then(|s| s.to_string().parse::<NumberingPattern>().ok());
                    alone.and_then(|a| Some(a.apply(None, &[page.number]).ok()?.to_string()))
                }
                _ => None,
            }
            .unwrap_or_else(|| at.to_string());
            Some((level, plain(&words), page))
        })
        .collect()
}

/// The words of a heading as a list of contents has them.
fn without_notes(body: &Content) -> String {
    let mut out = body.plain_text().to_string();
    let _ = body.traverse(&mut |el| -> ControlFlow<()> {
        if let Some(note) = el.to_packed::<FootnoteElem>()
            && let FootnoteBody::Content(note) = &note.body
        {
            out = out.replacen(note.plain_text().as_str(), "", 1);
        }
        ControlFlow::Continue(())
    });
    out
}

/// Words to compare, without quotation marks: Typst curls them only on the
/// page.
fn plain(words: &str) -> String {
    let marks = ['\'', '"', '‘', '’', '‚', '“', '”', '„', '«', '»', '‹', '›'];
    let words = words.replace(marks, "");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

const STYLES: [&str; 5] = ["TOC1", "TOC2", "TOC3", "TOC4", "TOC5"];

fn is_list(el: &HtmlElement) -> bool {
    matches!(tag(el).as_str(), "ol" | "ul")
}

fn is_heading(el: &HtmlElement) -> bool {
    matches!(tag(el).as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

/// The level of the headings in a list of them, from the tag. Typst keeps
/// `<h1>` for the document's title.
pub(crate) fn level(el: &HtmlElement) -> Option<usize> {
    let name = tag(el);
    let n = name.strip_prefix('h')?.parse::<usize>().ok()?;
    (2..=6).contains(&n).then(|| n - 1)
}

fn elements(el: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    })
}

/// The entry's own part of a list item, without the entries under it.
fn own(item: &HtmlElement) -> impl Iterator<Item = &HtmlNode> {
    item.children
        .iter()
        .filter(|c| !matches!(c, HtmlNode::Element(e) if is_list(e)))
}

/// The words of an entry without its number, as its heading has them.
fn words(nodes: &mut dyn Iterator<Item = &HtmlNode>, out: &mut String) {
    for node in nodes {
        match node {
            HtmlNode::Element(e)
                if attr(e, "class") == Some("prefix")
                    || attr(e, "role") == Some("doc-noteref")
                    || tag(e) == "sup"
                        && elements(e).any(|a| attr(a, "role") == Some("doc-noteref")) => {}
            HtmlNode::Element(e) => words(&mut e.children.iter(), out),
            HtmlNode::Text(text, _) => out.push_str(text),
            _ => {}
        }
    }
}

/// The ids the entries of the contents list `el` lead to, each with how deep
/// it is, or none when it is not laid out as Typst lays them out.
pub(crate) fn entries(el: &HtmlElement) -> Vec<(usize, Option<&str>)> {
    let mut out = Vec::new();
    if elements(el).all(|e| is_list(e) || is_heading(e)) {
        for list in elements(el).filter(|e| is_list(e)) {
            entries_in(list, 1, &mut out);
        }
    }
    out
}

fn entries_in<'a>(list: &'a HtmlElement, depth: usize, out: &mut Vec<(usize, Option<&'a str>)>) {
    for item in elements(list) {
        let link = own(item).find_map(|n| match n {
            HtmlNode::Element(e) => crate::docx::leads_to(e),
            _ => None,
        });
        out.push((depth, link));
        for under in elements(item).filter(|e| is_list(e)) {
            entries_in(under, depth + 1, out);
        }
    }
}

/// How deep Word is to look for headings when it writes the list again, or
/// nothing where that would list others than these: figures, or the headings
/// of one part.
fn reach(listed: &[(usize, Option<&str>)], headings: &[(usize, Option<&str>)]) -> Option<usize> {
    let deepest = listed.iter().map(|(depth, _)| *depth).max()?;
    let all: Vec<_> = headings.iter().filter(|(l, _)| *l <= deepest).collect();
    let same = all.len() == listed.len() && all.iter().zip(listed).all(|(h, l)| **h == *l);
    let more = headings.iter().any(|(l, _)| *l > deepest);
    same.then_some(if more { deepest } else { deepest.max(3) })
}

pub(crate) const FIELD_END: &str = "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";

pub(crate) fn field_start(what: &str) -> String {
    format!(
        "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {what} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>"
    )
}

impl Writer<'_> {
    /// Writes a contents list. Answers false for one that is not laid out as
    /// Typst lays them out, which is left to be written as it comes.
    pub(crate) fn contents(&mut self, el: &HtmlElement) -> bool {
        let listed = entries(el);
        if listed.is_empty() {
            return false;
        }
        self.finish_paragraph();
        let field = reach(&listed, &self.headings);
        let start = self.body.len();
        for part in elements(el) {
            if is_list(part) {
                break;
            }
            self.start_paragraph(Some("TOCHeading"));
            self.inlines(part, RunStyle::default());
            self.finish_paragraph();
        }
        let first = self.body.len();
        let mut from = 0;
        for list in elements(el).filter(|e| is_list(e)) {
            self.entries(list, 0, &mut from);
        }
        let what = match field {
            Some(depth) => format!("TOC \\o &quot;1-{depth}&quot; \\h \\z"),
            None => match self.numbers.lists(&listed) {
                Some(field) => field,
                None => return true,
            },
        };
        // The field goes round the entries, from inside the first of them to
        // inside the last.
        let open = field_start(&what);
        let at = self.body[first..].find("</w:pPr>").unwrap_or_default();
        self.body.insert_str(first + at + "</w:pPr>".len(), &open);
        self.body.truncate(self.body.len() - "</w:p>".len());
        self.body.push_str(FIELD_END);
        self.body.push_str("</w:p>");
        if field.is_none() {
            return true;
        }
        // What gives it a button to update it with.
        self.body.insert_str(start, "<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>");
        self.body.push_str("</w:sdtContent></w:sdt>");
        true
    }

    fn entries(&mut self, list: &HtmlElement, depth: usize, from: &mut usize) {
        for item in elements(list) {
            self.start_paragraph(Some(STYLES[depth.min(STYLES.len() - 1)]));
            let mut link = None;
            for node in own(item) {
                match node {
                    HtmlNode::Element(e) => {
                        link = link.or(crate::docx::leads_to(e));
                        match tag(e).as_str() {
                            "div" | "p" => self.inlines(e, RunStyle::default()),
                            _ => self.inline(node, RunStyle::default()),
                        }
                    }
                    _ => self.inline(node, RunStyle::default()),
                }
            }
            let level = link.and_then(|id| self.headings.iter().find(|h| h.1 == Some(id)));
            let level = level.map(|h| h.0);
            if let Some(name) = link.and_then(|id| self.bookmarks.get(id)).cloned() {
                let mut said = String::new();
                words(&mut own(item), &mut said);
                let said = plain(said.trim_start_matches([':', ' ', '\u{a0}']));
                // They come in the order of the document.
                let left = &self.pages[*from..];
                let found = left
                    .iter()
                    .position(|(l, words, _)| *l == level && *words == said);
                // A heading that nothing shows of has no level here, as over
                // the pages of a PDF.
                let found = found.or_else(|| {
                    let same = left.iter().position(|(_, words, _)| *words == said);
                    same.filter(|_| level.is_none())
                });
                let page = found.map(|n| {
                    *from += n + 1;
                    self.pages[*from - 1].2.clone()
                });
                let mut number = format!(
                    "<w:r><w:tab/></w:r>{}",
                    field_start(&format!("PAGEREF {name} \\h"))
                );
                if let Some(page) = page {
                    let _ = write!(number, "<w:r><w:t>{page}</w:t></w:r>");
                }
                number.push_str(FIELD_END);
                let p = self.paragraph();
                let end = "</w:hyperlink>";
                if p.xml.ends_with(end) {
                    p.xml.insert_str(p.xml.len() - end.len(), &number);
                } else {
                    p.xml.push_str(&number);
                }
                p.last = None;
            }
            self.finish_paragraph();
            for under in elements(item).filter(|e| is_list(e)) {
                self.entries(under, depth + 1, from);
            }
        }
    }
}
